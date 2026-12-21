//! In-process freshness hints for review preparation only. A cursor belongs to
//! one Catalog session and cannot establish continuity across a restart.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const LIMIT: usize = 8192;

#[derive(Default)]
struct State {
    generation: u64,
    gap: u64,
    /// Gaps in this session (metrics only).
    gaps: u64,
    paths: BTreeMap<PathBuf, u64>,
    roots: HashMap<u64, HashSet<PathBuf>>,
}

fn key(path: &Path) -> PathBuf {
    // Folding on case-sensitive volumes may cause an extra refresh. Preserve
    // component boundaries (e.g. target and target-old are independent).
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

impl State {
    fn gap(&mut self) {
        self.gaps += 1;
        self.generation += 1;
        self.gap = self.generation;
        self.paths.clear();
    }

    fn record(&mut self, path: &Path) {
        if self.paths.len() >= LIMIT {
            self.gap();
        }
        self.generation += 1;
        self.paths.insert(key(path), self.generation);
    }
}

#[derive(Default)]
pub(super) struct Session(Mutex<State>);

impl Session {
    pub(super) fn generation(&self) -> u64 {
        self.0.lock().map_or(0, |s| s.generation)
    }

    pub(super) fn gaps(&self) -> u64 {
        self.0.lock().map_or(0, |s| s.gaps)
    }

    pub(super) fn covered(&self, project: &Path) -> bool {
        self.0
            .lock()
            .is_ok_and(|s| s.roots.values().flatten().any(|r| project.starts_with(r)))
    }

    pub(super) fn changed(&self, path: &Path, since: u64) -> bool {
        let Ok(s) = self.0.lock() else { return true };
        if since < s.gap || since > s.generation {
            return true;
        }
        if since == s.generation {
            return false;
        }
        let path = key(path);
        path.ancestors()
            .any(|p| s.paths.get(p).is_some_and(|g| *g > since))
            || s.paths
                .range(path.clone()..)
                .take_while(|(p, _)| p.starts_with(&path))
                .any(|(_, g)| *g > since)
    }

    pub(super) fn invalidate(&self, path: &Path) {
        if let Ok(mut s) = self.0.lock() {
            s.record(path);
        }
    }

    pub(super) fn gap(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.gap();
        }
    }

    pub(super) fn register(self: &Arc<Self>) -> Result<Coverage, String> {
        let mut s = self.0.lock().map_err(|_| "Watch unavailable")?;
        s.generation += 1;
        let id = s.generation;
        s.roots.insert(id, HashSet::new());
        Ok(Coverage {
            session: self.clone(),
            id,
        })
    }
}

// Either the UI handle or the worker exiting ends this registration. The
// worker cannot restore coverage in a race with the user dropping the handle.
#[derive(Clone)]
pub(super) struct Coverage {
    pub(super) session: Arc<Session>,
    id: u64,
}

impl Coverage {
    pub(super) fn interrupt(&self) {
        if let Ok(mut s) = self.session.0.lock() {
            if let Some(roots) = s.roots.get_mut(&self.id) {
                roots.clear();
                s.gap();
            }
        }
    }

    pub(super) fn set(&self, root: &Path, active: bool) {
        if let Ok(mut s) = self.session.0.lock() {
            if let Some(roots) = s.roots.get_mut(&self.id) {
                if active {
                    roots.insert(root.to_owned());
                } else {
                    roots.remove(root);
                }
                s.record(root);
            }
        }
    }
}

impl Drop for Coverage {
    fn drop(&mut self) {
        if let Ok(mut s) = self.session.0.lock() {
            for root in s.roots.remove(&self.id).unwrap_or_default() {
                s.record(&root);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_is_local_and_ancestor_replacement_invalidates_descendants() {
        let session = Session::default();
        let cursor = session.generation();
        session.invalidate(Path::new("app/src/App.tsx"));
        assert!(session.changed(Path::new("APP"), cursor));
        assert!(!session.changed(Path::new("app/src-old"), cursor));
        assert!(!session.changed(Path::new("app/node_modules"), cursor));
        let next = session.generation();
        assert!(!session.changed(Path::new("app"), next));
        session.invalidate(Path::new("APP"));
        assert!(session.changed(Path::new("app/node_modules"), next));
    }

    #[test]
    fn forgetting_old_events_forces_reconciliation() {
        let session = Session::default();
        for n in 0..=LIMIT {
            session.invalidate(Path::new(&format!("app/{n}")));
        }
        assert!(session.changed(Path::new("app/0"), 0));
    }

    #[test]
    fn coverage_stops_immediately_and_cannot_reopen_after_drop() {
        let session = Arc::new(Session::default());
        let worker = session.register().unwrap();
        let handle = worker.clone();
        let root = Path::new("root");
        let project = root.join("app");
        assert!(!session.covered(&project));
        worker.set(root, true);
        assert!(session.covered(&project));
        let cursor = session.generation();
        drop(handle);
        worker.set(root, true);
        assert!(!session.covered(&project));
        assert!(session.changed(&project, cursor));
    }
}
