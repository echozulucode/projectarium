//! Background analysis: per-project observations and build output sizes,
//! saved with a cheap stamp so a later pass reuses them.
//!
//! A saved result is reused while all of these hold:
//! - the stamp is unchanged: the checkout's identity, its top-level entries
//!   and the Git files that move on commit, checkout, fetch or staging;
//! - the file watcher has not reported a change inside the project since;
//! - for an observation whose activity falls inside the age window, it is
//!   younger than a day, since the rating moves with the calendar.
//!
//! The stamp includes a listing-only summary of the project's own files
//! (count, size, newest time; build output, environments and `.git` left
//! out), so an edit anywhere in the sources is seen without opening a file.
//!
//! Results are hints for review. Every action still revalidates.
use super::*;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    sync::Mutex,
    time::{Instant, UNIX_EPOCH},
};

/// Seconds a saved observation with activity inside its window may be
/// reused without a change. Sizes and older observations do not age.
const OBSERVATION_AGE: i64 = 24 * 60 * 60;

#[derive(Default)]
pub(super) struct Session {
    /// Projects reported changed (by the watcher, a pending mark or a
    /// pass), with the kinds measured again since the report. A kind not
    /// yet measured again is not reused, whatever its stamp.
    dirty: Mutex<std::collections::HashMap<String, HashSet<String>>>,
    metrics: Mutex<BTreeMap<String, KindMetrics>>,
    /// While the watcher runs, a project's stamp is computed once and kept
    /// until the watcher reports a change in it (or 15 minutes pass), so
    /// startup, checks and sizes do not each list the whole project again.
    stamps: Mutex<std::collections::HashMap<String, (Instant, String)>>,
    /// One listing per project at a time: a caller that finds a listing
    /// of the same project under way waits for it and takes its stamp,
    /// rather than listing the tree a second time (PA-I77).
    listing: Mutex<std::collections::HashMap<String, std::sync::Arc<Mutex<()>>>>,
    pub(super) watching: std::sync::atomic::AtomicBool,
    /// Work the user started and is waiting for (a review, a cleanup).
    /// Background checks pause between projects while it runs (PA-I77).
    pub(super) foreground: std::sync::atomic::AtomicUsize,
    triggers: Mutex<TriggerMetrics>,
}

/// What started background work in this session, and how much it did.
/// Counts only: no project names or paths.
#[derive(Clone, Debug, Default, Serialize)]
pub struct TriggerMetrics {
    /// Watcher batches that settled after the debounce.
    pub batches: u64,
    /// Project ids the watcher marked pending (display only, no work).
    pub marked: u64,
    /// Calls of the `changed` callback, and ids passed in them. Each id
    /// asks the app to check activity and measure sizes again.
    pub emits: u64,
    pub emitted: u64,
    /// Calls of `refresh_project` (a walk of one project, with Git).
    pub refreshes: u64,
    /// Roots walked by `scan`, and folders visited by scans and refreshes.
    pub root_scans: u64,
    pub walked_dirs: u64,
    /// Root scans the watcher started, by cause.
    pub scans_outside: u64,
    pub scans_reconcile: u64,
    pub scans_lost: u64,
    pub scans_offline: u64,
    pub scans_reconnect: u64,
    /// Scheduled passes, and projects they found changed without a watcher
    /// report (a lost event or a change made while unwatched).
    pub passes: u64,
    pub unreported: u64,
    /// Wall time of scheduled passes and reconciliations (ms), including
    /// root scans they escalated to.
    pub pass_ms: u64,
    /// Project stamps computed from listings, and stamps answered from memory.
    pub stamps_fresh: u64,
    pub stamps_cached: u64,
    /// Review evidence gaps (every in-session freshness hint forgotten).
    pub gaps: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct KindMetrics {
    /// Answered from a saved result.
    pub reused: u64,
    /// Measured in this session, and their summed and slowest time (ms).
    pub measured: u64,
    pub measured_ms: u64,
    pub slowest_ms: u64,
    pub failed: u64,
    /// Why saved results were not reused.
    pub changed: u64,
    pub expired: u64,
    pub reported: u64,
    pub forced: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct AnalysisMetrics {
    pub kinds: BTreeMap<String, KindMetrics>,
    /// Saved results by kind: count and summed measuring time (ms).
    pub saved: Vec<(String, u64, u64)>,
    pub git_calls: u64,
    pub git_ms: u64,
    pub triggers: TriggerMetrics,
}

fn mark(meta: Option<fs::Metadata>, out: &mut String) {
    use std::fmt::Write as _;
    match meta {
        Some(m) => {
            let time = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis());
            let _ = write!(out, "{}:{}:{time};", u8::from(m.is_dir()), m.len());
        }
        None => out.push_str("-;"),
    }
}

/// Metadata only: no file contents are read.
pub(super) fn stamp(c: &Candidate) -> Res<String> {
    if identity(&c.path)? != c.id {
        return Err("Checkout identity changed. Refresh the catalog.".into());
    }
    let mut out = String::new();
    let meta = |p: &Path| fs::symlink_metadata(p).ok();
    mark(meta(&c.path), &mut out);
    let mut entries = fs::read_dir(&c.path)
        .map_err(err)?
        .take(4096)
        .filter_map(|e| e.ok())
        // Git's own folder is covered by the files below; its timestamp
        // moves whenever Git briefly creates a lock or temporary file.
        .filter(|e| !e.file_name().eq_ignore_ascii_case(".git"))
        .map(|e| (e.file_name(), fs::symlink_metadata(e.path()).ok()))
        .collect::<Vec<_>>();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, m) in entries {
        out.push_str(&name.to_string_lossy());
        // Never list packages or build profiles during catch-up. Windows
        // does not propagate a new binary's timestamp to the target root,
        // so check the two standard Cargo profile folders directly.
        let cargo = name.eq_ignore_ascii_case("target")
            && m.as_ref().is_some_and(|m| m.is_dir() && !linked(m));
        mark(m, &mut out);
        if cargo {
            for profile in ["debug", "release"] {
                mark(meta(&c.path.join(&name).join(profile)), &mut out);
            }
        }
    }
    let git = c.path.join(".git");
    for part in [
        "HEAD",
        "index",
        "packed-refs",
        "config",
        "FETCH_HEAD",
        "logs/HEAD",
        "refs/heads",
        "refs/remotes",
        "refs/stash",
    ] {
        mark(meta(&git.join(part)), &mut out);
    }
    out.push_str(&preview::source_summary(&c.path, &|| false)?);
    Ok(out)
}

fn now() -> i64 {
    index::now()
}

impl Catalog {
    /// Reuse a saved result for `kind`, or measure and save a new one.
    pub(super) fn analyzed<T: Serialize + serde::de::DeserializeOwned>(
        &self,
        c: &Candidate,
        kind: &str,
        force: bool,
        timeless: impl Fn(&T) -> bool,
        measure: impl FnOnce() -> Res<T>,
    ) -> Res<T> {
        let stamp = self.stamp_now(c)?;
        let reported = self
            .analysis
            .dirty
            .lock()
            .map(|d| d.get(&c.id).is_some_and(|kinds| !kinds.contains(kind)))
            .unwrap_or(true);
        let saved = index::cache_get(&self.db, &c.id, kind)?;
        let reason = match &saved {
            _ if force => Some("forced"),
            None => None,
            Some(s) if s.stamp != stamp => Some("changed"),
            Some(_) if reported => Some("reported"),
            Some(s) if s.measured > now() + 60 => Some("expired"),
            Some(s) => match serde_json::from_str::<T>(&s.value) {
                Ok(value) if timeless(&value) || now() - s.measured <= OBSERVATION_AGE => {
                    self.count(kind, |m| m.reused += 1);
                    return Ok(value);
                }
                Ok(_) => Some("expired"),
                Err(_) => Some("changed"),
            },
        };
        let clock = Instant::now();
        let measured = now();
        let result = measure();
        let ms = clock.elapsed().as_millis() as u64;
        self.count(kind, |m| {
            match reason {
                Some("forced") => m.forced += 1,
                Some("changed") => m.changed += 1,
                Some("reported") => m.reported += 1,
                Some("expired") => m.expired += 1,
                _ => (),
            }
            if result.is_ok() {
                m.measured += 1;
                m.measured_ms += ms;
                m.slowest_ms = m.slowest_ms.max(ms);
            } else {
                m.failed += 1;
            }
        });
        let value = result?;
        // Save only when nothing moved while measuring (a fresh listing).
        if self.stamp_fresh(c).as_deref() == Ok(stamp.as_str()) {
            index::cache_put(
                &self.db,
                &c.id,
                kind,
                &index::Cached {
                    stamp,
                    measured,
                    ms,
                    value: serde_json::to_string(&value).map_err(err)?,
                },
            )?;
            if let Ok(mut dirty) = self.analysis.dirty.lock() {
                if let Some(kinds) = dirty.get_mut(&c.id) {
                    kinds.insert(kind.to_string());
                }
            }
        }
        Ok(value)
    }

    /// Aggregate local wall time without collecting checkout names or paths.
    pub(super) fn measured_stage<T>(&self, kind: &str, run: impl FnOnce() -> Res<T>) -> Res<T> {
        let start = Instant::now();
        let result = run();
        let elapsed = start.elapsed().as_millis() as u64;
        self.count(kind, |m| {
            m.measured += 1;
            m.measured_ms += elapsed;
            m.slowest_ms = m.slowest_ms.max(elapsed);
            if result.is_err() {
                m.failed += 1;
            }
        });
        result
    }

    pub(super) fn count(&self, kind: &str, f: impl FnOnce(&mut KindMetrics)) {
        let key = if kind.starts_with("observe") {
            "observe"
        } else {
            kind
        };
        if let Ok(mut m) = self.analysis.metrics.lock() {
            f(m.entry(key.into()).or_default());
        }
    }

    /// The watcher saw a change inside these projects.
    pub(super) fn changed(&self, ids: impl IntoIterator<Item = String>) {
        let ids: Vec<String> = ids.into_iter().collect();
        if let Ok(mut stamps) = self.analysis.stamps.lock() {
            for id in &ids {
                stamps.remove(id);
            }
        }
        if let Ok(mut dirty) = self.analysis.dirty.lock() {
            for id in ids {
                dirty.insert(id, HashSet::new());
            }
        }
    }

    /// Projects reported changed and not measured since: their saved
    /// stamps are known to be old.
    pub(super) fn reported(&self) -> Vec<String> {
        self.analysis
            .dirty
            .lock()
            .map(|d| {
                d.iter()
                    .filter(|(_, kinds)| kinds.is_empty())
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Forget saved analysis for one project, or for every project of a root,
    /// so the next pass measures again.
    pub fn reindex(&self, project: Option<&str>, root: Option<&str>) -> Res<()> {
        if let Some(path) = project.and_then(|id| self.folder(id).ok()) {
            self.dirty.invalidate(&path);
        } else {
            self.dirty.gap();
        }
        let ids: Vec<String> = project.map(String::from).into_iter().collect();
        index::cache_forget(&self.db, &ids, root)
    }

    pub fn analysis_metrics(&self) -> Res<AnalysisMetrics> {
        Ok(AnalysisMetrics {
            kinds: self
                .analysis
                .metrics
                .lock()
                .map(|m| m.clone())
                .unwrap_or_default(),
            saved: index::cache_summary(&self.db)?,
            git_calls: discovery::git_invocations(),
            git_ms: discovery::git_micros() / 1000,
            triggers: self.trigger_metrics(),
        })
    }

    pub(super) fn trigger(&self, f: impl FnOnce(&mut TriggerMetrics)) {
        if let Ok(mut t) = self.analysis.triggers.lock() {
            f(&mut t);
        }
    }

    /// Counters of what started background work in this session.
    pub fn trigger_metrics(&self) -> TriggerMetrics {
        let mut t = self
            .analysis
            .triggers
            .lock()
            .map(|t| t.clone())
            .unwrap_or_default();
        t.gaps = self.dirty.gaps();
        t
    }
}

/// Marks work the user is waiting for until dropped; see
/// [`Catalog::foreground`].
pub struct Foreground(std::sync::Arc<Session>);

impl Drop for Foreground {
    fn drop(&mut self) {
        self.0
            .foreground
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Catalog {
    /// Work the user started (a review, a cleanup) runs ahead of
    /// background checks while the returned guard lives.
    pub fn foreground(&self) -> Foreground {
        self.analysis
            .foreground
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Foreground(self.analysis.clone())
    }

    /// Background work calls this between projects: it waits while
    /// user-started work runs, at most two minutes, so the disk serves the
    /// user first. Never call it from inside foreground work.
    pub fn yield_to_foreground(&self) {
        let start = Instant::now();
        while self
            .analysis
            .foreground
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
            && start.elapsed() < std::time::Duration::from_secs(120)
            && !self.cancel.load(std::sync::atomic::Ordering::Acquire)
        {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    fn stamp_now(&self, c: &Candidate) -> Res<String> {
        use std::sync::atomic::Ordering;
        if self.analysis.watching.load(Ordering::Relaxed) {
            if let Ok(stamps) = self.analysis.stamps.lock() {
                if let Some((at, s)) = stamps.get(&c.id) {
                    if at.elapsed() < std::time::Duration::from_secs(900) {
                        let s = s.clone();
                        drop(stamps);
                        self.trigger(|t| t.stamps_cached += 1);
                        return Ok(s);
                    }
                }
            }
        }
        self.stamp_fresh(c)
    }
    /// The watcher now reports changes, so stamps can be kept.
    pub(super) fn analysis_watching(&self) {
        self.analysis
            .watching
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    fn stamp_fresh(&self, c: &Candidate) -> Res<String> {
        let asked = Instant::now();
        let turn = self
            .analysis
            .listing
            .lock()
            .map(|mut l| l.entry(c.id.clone()).or_default().clone())
            .ok();
        let _turn = turn
            .as_ref()
            .map(|t| t.lock().unwrap_or_else(|e| e.into_inner()));
        // A listing that started after this call was made saw every change
        // this caller could have seen: share it.
        if let Ok(stamps) = self.analysis.stamps.lock() {
            if let Some((at, s)) = stamps.get(&c.id) {
                if *at > asked {
                    let s = s.clone();
                    drop(stamps);
                    self.trigger(|t| t.stamps_cached += 1);
                    return Ok(s);
                }
            }
        }
        self.trigger(|t| t.stamps_fresh += 1);
        let started = Instant::now();
        let s = stamp(c)?;
        if let Ok(mut stamps) = self.analysis.stamps.lock() {
            // Dated when the listing began: a change after that may be missed.
            stamps.insert(c.id.clone(), (started, s.clone()));
        }
        Ok(s)
    }

    /// Whether this project changed since its results were saved, without
    /// measuring anything: used at startup to find projects that changed
    /// while the app was closed. A project with nothing saved yet is left to
    /// the background pass, which measures it anyway.
    pub(super) fn changed_since_saved(&self, c: &Candidate, saved: &[String]) -> bool {
        match self.stamp_fresh(c) {
            Ok(now) => !saved.contains(&now),
            Err(_) => true,
        }
    }
}
