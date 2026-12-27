//! Confirmed cleanups run in the background, one after another (R6.36).
//! Confirming binds the review to a live check (`accept_cleanup`) and puts
//! it in this queue; the dialog closes and another review can open at once.
//! The queue's state goes to the window as `cleanup-jobs` events.
use catalog::{AcceptedCleanup, Catalog};
use model::{ActionReceipt, PreviewMode};
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter};

#[derive(Clone, Serialize)]
pub struct CleanupJob {
    /// The review's operation ID.
    pub id: String,
    pub mode: PreviewMode,
    /// Project IDs and folders.
    pub projects: Vec<(String, std::path::PathBuf)>,
    /// What the accepted items held when reviewed.
    pub bytes: u64,
    pub items: usize,
    /// `queued`, `running`, `done` or `failed`.
    pub state: &'static str,
    /// Item being cleaned and how many there are.
    pub progress: Option<(usize, usize)>,
    pub receipt: Option<ActionReceipt>,
    /// Free space on the drive before and after this cleanup ran.
    pub space: Option<Space>,
    pub error: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Space {
    pub before: Option<crate::space::SpaceSample>,
    pub after: Option<crate::space::SpaceSample>,
}

#[derive(Default)]
struct State {
    jobs: Vec<CleanupJob>,
    waiting: VecDeque<AcceptedCleanup>,
    running: bool,
}

#[derive(Default, Clone)]
pub struct Queue(Arc<Mutex<State>>);

impl Queue {
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut state)
    }
    pub fn list(&self) -> Vec<CleanupJob> {
        self.with(|s| s.jobs.clone())
    }
    fn emit(&self, app: &AppHandle) {
        let _ = app.emit("cleanup-jobs", self.list());
    }
    /// Queued or running cleanups.
    pub fn active(&self) -> usize {
        self.with(|s| {
            s.jobs
                .iter()
                .filter(|j| matches!(j.state, "queued" | "running"))
                .count()
        })
    }
    /// Forget finished jobs, or one of them.
    pub fn dismiss(&self, app: &AppHandle, id: Option<String>) {
        self.with(|s| {
            s.jobs.retain(|j| {
                matches!(j.state, "queued" | "running") || id.as_ref().is_some_and(|id| *id != j.id)
            })
        });
        self.emit(app);
    }
    fn update(&self, id: &str, f: impl FnOnce(&mut CleanupJob)) {
        self.with(|s| {
            if let Some(job) = s.jobs.iter_mut().find(|j| j.id == id) {
                f(job)
            }
        })
    }

    pub fn push(&self, app: &AppHandle, cat: &Catalog, accepted: AcceptedCleanup) -> CleanupJob {
        let job = CleanupJob {
            id: accepted.operation_id().to_string(),
            mode: accepted.mode(),
            projects: accepted.projects(),
            bytes: accepted.bytes(),
            items: accepted.items(),
            state: "queued",
            progress: None,
            receipt: None,
            space: None,
            error: None,
        };
        let start = self.with(|s| {
            s.jobs.push(job.clone());
            s.waiting.push_back(accepted);
            !std::mem::replace(&mut s.running, true)
        });
        self.emit(app);
        if start {
            let queue = self.clone();
            let app = app.clone();
            let cat = cat.clone();
            std::thread::spawn(move || queue.work(&app, &cat));
        }
        job
    }

    fn work(&self, app: &AppHandle, cat: &Catalog) {
        loop {
            let Some(next) = self.with(|s| {
                let next = s.waiting.pop_front();
                s.running = next.is_some();
                next
            }) else {
                return;
            };
            let id = next.operation_id().to_string();
            self.update(&id, |j| j.state = "running");
            self.emit(app);
            let before = crate::space::sample(cat.home_path());
            let result = {
                // An update waits for the queue, then for this gate.
                let _work = crate::WORK_GATE.read().unwrap_or_else(|e| e.into_inner());
                // The user is waiting for this: background checks pause.
                let _first = cat.foreground();
                cat.run_cleanup(next, |n, total, _| {
                    self.update(&id, |j| j.progress = Some((n, total)));
                    self.emit(app);
                })
            };
            let after = crate::space::sample(cat.home_path());
            self.update(&id, |j| j.space = Some(Space { before, after }));
            let mut cleaned = vec![];
            match result {
                Ok(receipt) => {
                    cleaned = receipt
                        .items
                        .iter()
                        .map(|i| i.entry.checkout_id.clone())
                        .collect();
                    let failed = receipt.items.iter().any(|i| {
                        !matches!(
                            i.status.as_str(),
                            "deleted" | "recycled" | "already_absent" | "quarantined"
                        )
                    });
                    self.update(&id, |j| {
                        j.state = if failed { "failed" } else { "done" };
                        j.receipt = Some(receipt);
                    });
                }
                Err(e) => self.update(&id, |j| {
                    j.state = "failed";
                    j.error = Some(e);
                }),
            }
            self.emit(app);
            cleaned.sort();
            cleaned.dedup();
            if !cleaned.is_empty() {
                remeasure(app, cat, cleaned);
            }
        }
    }
}

/// Measure the cleaned projects again right away, so their sizes and saved
/// lists match what is left (PA-I72).
pub fn remeasure(app: &AppHandle, cat: &Catalog, ids: Vec<String>) {
    let after = cat.clone();
    let notify = app.clone();
    std::thread::spawn(move || {
        let Ok(_work) = crate::WORK_GATE.try_read() else {
            return;
        };
        if crate::UPDATING.load(std::sync::atomic::Ordering::SeqCst) {
            // The cleanup already marked its project pending. The updated
            // app can measure it rather than racing its own installer.
            return;
        }
        for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
            let _ = after.remeasure_cleanup(ids.clone(), mode);
        }
        // The deletions above were ours and are now measured: let the
        // watcher's debounce settle, then drop the marks they caused.
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let _ = after.settle_own_changes(&ids);
        let _ = notify.emit("analysis-changed", ids);
    });
}
