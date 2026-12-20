use super::*;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use std::{
    collections::HashSet,
    sync::{mpsc, Mutex},
    thread,
    time::{Duration, Instant},
};

pub struct Watcher {
    stop: Arc<AtomicBool>,
    _coverage: dirty::Coverage,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}

// The queue stores one dirty bit. Rename, dropped events and overflow all request
// reconciliation, never a removal inferred from a file event.
/// Least time between two rescans the watcher starts: 3 minutes, or
/// `PROJECTARIUM_RESCAN_GAP_MS` (tests).
fn rescan_gap() -> Duration {
    std::env::var("PROJECTARIUM_RESCAN_GAP_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(Duration::from_secs(180), Duration::from_millis)
}

fn directory_hint(e: &Event) -> bool {
    matches!(e.kind, EventKind::Modify(notify::event::ModifyKind::Any))
        && !e.paths.is_empty()
        && e.paths
            .iter()
            .all(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !linked(&m)))
}

fn discover(e: &Event, hint: bool) -> bool {
    if e.paths.iter().all(|p| locations::sensitive(p)) {
        return false;
    }
    match e.kind {
        EventKind::Access(_) => false,
        // Windows reports directory timestamp hints even while enumerating a
        // reference checkout. Retain file events, unknown paths, reparse points,
        // creates, removals, renames and overflow. Periodic reconciliation still
        // covers dropped notifications and directory permission changes.
        EventKind::Modify(notify::event::ModifyKind::Any) => !hint,
        EventKind::Modify(notify::event::ModifyKind::Data(_)) => e.paths.iter().any(|p| {
            let s = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            matches!(
                s.as_str(),
                "readme.md" | ".gitignore" | ".git" | "head" | "index" | "packed-refs" | "exclude"
            ) || s.starts_with("licen")
                || s.starts_with("copying")
                || p.components().any(|c| c.as_os_str() == ".git")
        }),
        _ => true,
    }
}

/// Changes collected between two watcher ticks.
#[derive(Default)]
struct Changes {
    /// Paths of events that may change discovery or catalog metadata.
    discovery: HashSet<PathBuf>,
    /// Paths of any other event: they only make saved sizes and hints old.
    touched: HashSet<PathBuf>,
    /// Lost events or overflow: reconcile every root.
    everything: bool,
    /// When the last event arrived.
    latest: Option<Instant>,
}

fn collect(coverage: &dirty::Coverage, changes: &Mutex<Changes>, event: notify::Result<Event>) {
    // Invalidate even sensitive paths and ordinary writes before discovery
    // filtering or debounce. A rename invalidates both old and new locations.
    let e = match event {
        Ok(e) if !e.need_rescan() && matches!(e.kind, EventKind::Access(_)) => return,
        Ok(e) if !e.need_rescan() && !e.paths.is_empty() => e,
        _ => {
            coverage.interrupt();
            if let Ok(mut c) = changes.lock() {
                c.latest = Some(Instant::now());
                c.everything = true;
            }
            return;
        }
    };
    let hint = directory_hint(&e);
    if !hint {
        for path in &e.paths {
            coverage.session.invalidate(path);
        }
    }
    let relevant = discover(&e, hint);
    let Ok(mut c) = changes.lock() else { return };
    c.latest = Some(Instant::now());
    for p in e.paths {
        if relevant {
            c.discovery.insert(p);
        } else if !locations::sensitive(&p) {
            c.touched.insert(p);
        }
    }
}

/// Inside a known project, only these change what discovery and the
/// catalog record; anything else just makes saved sizes and hints old.
fn metadata_change(project: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(project) else {
        return true;
    };
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    match parts.as_slice() {
        [] => true,
        [name] => {
            matches!(name.as_str(), "readme.md" | ".gitmodules" | ".git")
                || name.starts_with("licen")
                || name.starts_with("copying")
        }
        [first, ..] if first == ".git" => true,
        // A repository created deeper inside may be a nested checkout.
        [.., last] => last == ".git",
    }
}

/// The deepest known project containing `path`, if any.
fn owner<'a>(projects: &'a [(PathBuf, String)], path: &Path) -> Option<&'a (PathBuf, String)> {
    projects
        .iter()
        .filter(|(p, _)| path.starts_with(p))
        .max_by_key(|(p, _)| p.as_os_str().len())
}

impl Catalog {
    pub fn watch(&self, progress: Arc<Progress<'static>>) -> Res<Watcher> {
        self.watch_with(progress, Arc::new(|_| {}))
    }
    /// Watch every root. Changes inside a known project mark its saved
    /// analysis old and call `changed`; Git and README changes recheck that
    /// project only; anything else rescans the root it belongs to.
    pub fn watch_with(
        &self,
        progress: Arc<Progress<'static>>,
        changed: Arc<dyn Fn(Vec<String>) + Send + Sync>,
    ) -> Res<Watcher> {
        let cat = self.clone();
        self.analysis_watching();
        let changes = Arc::new(Mutex::new(Changes::default()));
        let incoming = changes.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let coverage = self.dirty.register()?;
        let handle = Watcher {
            stop: stop.clone(),
            _coverage: coverage.clone(),
        };
        let callback = coverage.clone();
        let (send, recv) = mpsc::sync_channel(1);
        let mut backend = RecommendedWatcher::new(
            move |e| {
                collect(&callback, &incoming, e);
                let _ = send.try_send(());
            },
            Config::default().with_follow_symlinks(false),
        )
        .map_err(err)?;
        thread::Builder::new()
            .name("catalog-watch".into())
            .spawn(move || {
                let mut watched = HashSet::<PathBuf>::new();
                let mut next = Instant::now();
                let mut dirty = None;
                let mut offline = HashSet::new();
                let mut reconnect = HashSet::new();
                let mut projects: Vec<(PathBuf, String)> = Vec::new();
                let mut projects_at = Instant::now();
                let mut recheck = HashSet::<String>::new();
                let mut scoped = HashSet::<String>::new();
                let mut all = false;
                let gap = rescan_gap();
                let mut last_scan: Option<Instant> = None;

                // Some OS backends can silently drop a burst of notifications.
                let mut reconcile = Instant::now() + Duration::from_secs(900);
                while !stop.load(Ordering::Acquire) {
                    if Instant::now() >= next {
                        next = Instant::now() + Duration::from_millis(500);
                        if let Ok(roots) = cat.visible_roots() {
                            let paths: HashSet<_> = roots
                                .iter()
                                .filter(|r| checked_directory(&r.path).as_ref() == Ok(&r.id))
                                .map(|r| r.path.clone())
                                .collect();
                            let missing: HashSet<_> = roots
                                .iter()
                                .filter(|r| !paths.contains(&r.path))
                                .map(|r| r.id.clone())
                                .collect();
                            if missing != offline {
                                // A returning drive does not invalidate unrelated roots.
                                reconnect.extend(offline.difference(&missing).cloned());
                                if missing.difference(&offline).next().is_some() {
                                    dirty = Some(Instant::now());
                                    all = true;
                                }
                                offline = missing;
                            }
                            watched.retain(|p| {
                                if paths.contains(p) {
                                    true
                                } else {
                                    coverage.set(p, false);
                                    let _ = backend.unwatch(p);
                                    dirty = Some(Instant::now());
                                    all = true;
                                    false
                                }
                            });
                            for p in paths {
                                if !watched.contains(&p)
                                    && backend.watch(&p, RecursiveMode::Recursive).is_ok()
                                {
                                    coverage.set(&p, true);
                                    watched.insert(p);
                                }
                            }
                        }
                    }
                    if Instant::now() >= reconcile {
                        cat.dirty.gap();
                        dirty.get_or_insert_with(Instant::now);
                        all = true;
                        reconcile = Instant::now() + Duration::from_secs(900);
                    }
                    let _ = recv.recv_timeout(Duration::from_millis(80));
                    // Let a burst (a build, a checkout) settle first.
                    let settled = changes.lock().ok().and_then(|mut c| {
                        c.latest
                            .is_some_and(|t| t.elapsed() >= Duration::from_millis(400))
                            .then(|| std::mem::take(&mut *c))
                    });
                    if let Some(c) = settled {
                        if c.everything {
                            // A backend error can also mean a dead subscription.
                            // Re-establish watches on the following root tick.
                            for p in watched.drain() {
                                coverage.set(&p, false);
                                let _ = backend.unwatch(&p);
                            }
                            all = true;
                            dirty.get_or_insert_with(Instant::now);
                        }
                        if !c.discovery.is_empty() || !c.touched.is_empty() {
                            if projects.is_empty() || projects_at.elapsed() > Duration::from_secs(5)
                            {
                                projects = cat
                                    .search(Query::default())
                                    .map(|rows| {
                                        rows.into_iter()
                                            .map(|r| (r.candidate.path, r.candidate.id))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                projects_at = Instant::now();
                            }
                            let mut touched = HashSet::new();
                            let mut removed = false;
                            for p in &c.touched {
                                if let Some((_, id)) = owner(&projects, p) {
                                    touched.insert(id.clone());
                                }
                            }
                            for p in &c.discovery {
                                match owner(&projects, p) {
                                    Some((path, id)) if !metadata_change(path, p) => {
                                        touched.insert(id.clone());
                                    }
                                    Some((path, id)) if p != path => {
                                        touched.insert(id.clone());
                                        recheck.insert(id.clone());
                                    }
                                    // Something outside every project left (moved
                                    // or deleted): drop projects that went with
                                    // it, no scan of the root.
                                    _ if fs::symlink_metadata(p).is_err()
                                        && cat.remove_missing_below(p).is_ok() =>
                                    {
                                        removed = true;
                                    }
                                    _ => {
                                        dirty.get_or_insert_with(Instant::now);
                                        if let Ok(roots) = cat.visible_roots() {
                                            match roots.iter().find(|r| p.starts_with(&r.path)) {
                                                Some(r) => {
                                                    scoped.insert(r.id.clone());
                                                }
                                                None => all = true,
                                            }
                                        }
                                    }
                                }
                            }
                            if removed {
                                if let Ok(states) = cat.roots() {
                                    for s in states {
                                        progress(s.last);
                                    }
                                }
                            }
                            if !touched.is_empty() {
                                let ids: Vec<String> = touched.into_iter().collect();
                                cat.changed(ids.clone());
                                changed(ids);
                            }
                        }
                    }
                    if !recheck.is_empty() && dirty.is_none() {
                        let ids: Vec<String> = recheck.iter().cloned().collect();
                        for id in ids {
                            match cat.refresh_project(&id, &*progress) {
                                Err(e) if e.starts_with("Catalog busy") => break,
                                Err(_) => {
                                    recheck.remove(&id);
                                    // Deleted: drop it without a scan. Replaced
                                    // or unreadable: let the root decide.
                                    let gone = projects
                                        .iter()
                                        .find(|(_, i)| *i == id)
                                        .map(|(p, _)| p.clone())
                                        .filter(|p| fs::symlink_metadata(p).is_err());
                                    match gone.map(|p| cat.remove_missing_below(&p)) {
                                        Some(Ok(_)) => {
                                            if let Ok(states) = cat.roots() {
                                                for s in states {
                                                    progress(s.last);
                                                }
                                            }
                                        }
                                        _ => {
                                            dirty.get_or_insert_with(Instant::now);
                                            all = true;
                                        }
                                    }
                                }
                                Ok(_) => {
                                    recheck.remove(&id);
                                }
                            }
                        }
                    }
                    // Rescans the watcher starts are rate-limited: a busy
                    // tree (assets moving, builds) is reconciled at most once
                    // per interval, with the latest changes.
                    if dirty.is_some_and(|t| t.elapsed() >= Duration::from_millis(250))
                        && last_scan.is_none_or(|t| t.elapsed() >= gap)
                    {
                        last_scan = Some(Instant::now());
                        let target = if all || scoped.len() != 1 {
                            None
                        } else {
                            scoped.iter().next().cloned()
                        };
                        let result = match &target {
                            Some(id) => cat.scan(Some(id.clone()), false, &*progress),
                            None => cat.scan(None, false, &*progress),
                        };
                        match result {
                            Err(e) if e.starts_with("Catalog busy") => dirty = Some(Instant::now()),
                            Err(message) => {
                                progress(ScanEvent {
                                    outcome: ScanOutcome::Partial,
                                    message,
                                    ..Default::default()
                                });
                                dirty = None;
                                scoped.clear();
                                all = false;
                            }
                            Ok(_) => {
                                dirty = None;
                                scoped.clear();
                                all = false;
                                recheck.clear();
                                projects.clear();
                                if target.is_none() {
                                    reconnect.clear();
                                }
                            }
                        }
                    } else if dirty.is_none() && !reconnect.is_empty() {
                        // Let a manual retry win if it has already reconciled this root.
                        if let Ok(states) = cat.roots() {
                            reconnect.retain(|id| {
                                if !states.iter().any(|s| {
                                    &s.root.id == id && s.last.outcome == ScanOutcome::Unavailable
                                }) {
                                    return false;
                                }
                                matches!(cat.scan(Some(id.clone()), false, &*progress),
                                    Err(e) if e.starts_with("Catalog busy"))
                            });
                        }
                    }
                }
            })
            .map_err(err)?;
        Ok(handle)
    }
}

#[test]
fn overflow_requests_reconciliation_even_without_paths() {
    let overflow = Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan);
    for event in [Ok(overflow), Err(notify::Error::generic("lost events"))] {
        let changes = Mutex::new(Changes::default());
        let coverage = Arc::new(dirty::Session::default()).register().unwrap();
        collect(&coverage, &changes, event);
        assert!(changes.lock().unwrap().everything);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{ModifyKind, RemoveKind};
    #[test]
    fn rename_invalidates_both_trees() {
        let changes = Mutex::new(Changes::default());
        let session = Arc::new(dirty::Session::default());
        let callback = session.register().unwrap();
        let cursor = session.generation();
        let rename = Event::new(EventKind::Modify(ModifyKind::Name(
            notify::event::RenameMode::Both,
        )))
        .add_path("app/old".into())
        .add_path("app/new".into());
        collect(&callback, &changes, Ok(rename));
        assert!(session.changed(Path::new("app/old/module"), cursor));
        assert!(session.changed(Path::new("app/new/module"), cursor));
        assert!(!session.changed(Path::new("app/other/module"), cursor));
    }
    #[test]
    fn cleanup_invalidation_precedes_discovery_filters_and_debounce() {
        let changes = Mutex::new(Changes::default());
        let session = Arc::new(dirty::Session::default());
        let callback = session.register().unwrap();
        callback.set(Path::new("app"), true);
        let cursor = session.generation();
        for name in [
            "app/.git/index",
            "app/src/main.rs",
            "app/node_modules/pkg/.env",
        ] {
            let write = Event::new(EventKind::Modify(ModifyKind::Data(
                notify::event::DataChange::Any,
            )));
            collect(&callback, &changes, Ok(write.add_path(name.into())));
            assert!(session.changed(Path::new(name), cursor));
        }
        assert!(!session.changed(Path::new("app/target"), cursor));
        let overflow = Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan);
        collect(&callback, &changes, Ok(overflow));
        assert!(session.changed(Path::new("app/target"), cursor));
        assert!(!session.covered(Path::new("app")));
    }

    #[test]
    fn directory_timestamp_hints_do_not_dismiss_a_preview() {
        let root = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let file = root.path().join(".gitignore");
        fs::write(&file, "reference/").unwrap();
        let change = Event::new(EventKind::Modify(ModifyKind::Any));
        let hint = change.clone().add_path(root.path().into());
        let session = Arc::new(dirty::Session::default());
        let callback = session.register().unwrap();
        let cursor = session.generation();
        collect(&callback, &Mutex::new(Changes::default()), Ok(hint.clone()));
        assert!(!session.changed(&file, cursor));
        assert!(directory_hint(&hint));
        assert!(!directory_hint(&change.clone().add_path(file)));
        assert!(!directory_hint(
            &change.add_path(root.path().join("missing"))
        ));
        assert!(!directory_hint(
            &Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(root.path().into())
        ));
    }
}
