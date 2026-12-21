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
    lost: Box<dyn Fn() + Send + Sync>,
}

impl Watcher {
    /// Tests: behave as if the backend reported lost events or overflow.
    #[doc(hidden)]
    pub fn simulate_lost_events(&self) {
        (self.lost)()
    }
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

/// Scheduled reconciliation interval: 15 minutes, or
/// `PROJECTARIUM_RECONCILE_MS` (tests).
fn reconcile_interval() -> Duration {
    std::env::var("PROJECTARIUM_RECONCILE_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(Duration::from_secs(900), Duration::from_millis)
}

/// Why the watcher started a prompt root scan (metrics).
#[derive(Clone, Copy, Default, PartialEq)]
enum Cause {
    #[default]
    Outside,
    Offline,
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

/// The folder an archive moves a project into just before deleting it
/// (`.<name>.archived-<id>`): Projectarium's own work, not a new project, so
/// it never starts a scan of its root (PA-I72).
fn archive_aside(path: &Path) -> bool {
    path.components().any(|c| {
        c.as_os_str().to_str().is_some_and(|n| {
            n.starts_with('.')
                && n.rsplit_once(".archived-").is_some_and(|(_, id)| {
                    id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit())
                })
        })
    })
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
    if e.paths.iter().all(|p| archive_aside(p)) {
        return;
    }
    let hint = directory_hint(&e);
    if !hint {
        for path in &e.paths {
            coverage.session.invalidate(path);
        }
    }
    // A directory timestamp hint alone changes nothing a pass would measure.
    // Windows reports one when a folder is merely listed, so treating it as
    // a change made every measurement mark its own project pending again.
    // Entries added, removed or written inside report their own events.
    if hint {
        return;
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

/// Top-level files whose text the catalog shows (README, license) or that
/// define submodules. A change rechecks the project promptly: these are
/// rare, cheap for folder projects, and visible in the list.
fn shown_metadata(project: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(project) else {
        return false;
    };
    let mut parts = rel.components();
    let (Some(name), None) = (parts.next(), parts.next()) else {
        return false;
    };
    let name = name.as_os_str().to_string_lossy().to_ascii_lowercase();
    name == "readme.md"
        || name == ".gitmodules"
        || name.starts_with("licen")
        || name.starts_with("copying")
}

/// The callback type for project ids.
pub type Ids = Arc<dyn Fn(Vec<String>) + Send + Sync>;

impl Catalog {
    pub fn watch(&self, progress: Arc<Progress<'static>>) -> Res<Watcher> {
        self.watch_with(progress, Arc::new(|_| {}))
    }
    /// Earlier interface: `changed` receives both the immediate pending
    /// marks and the ids of each scheduled pass.
    pub fn watch_with(&self, progress: Arc<Progress<'static>>, changed: Ids) -> Res<Watcher> {
        self.watch_scheduled(progress, changed.clone(), changed)
    }
    /// Watch every root.
    ///
    /// Review evidence is invalidated at once for every event (before any
    /// debounce or filter). A change inside a known project only marks it
    /// pending and calls `pending` (display only; nothing is measured).
    /// README, license and `.gitmodules` edits also recheck that project's
    /// catalog details promptly. A new folder outside every project rescans
    /// its root (at most once per rescan gap) so a new project is listed;
    /// other changes outside projects wait for the scheduled pass.
    ///
    /// The scheduled pass (every 15 minutes, `PROJECTARIUM_RECONCILE_MS`)
    /// compares walked folders and project stamps from listings
    /// (`reconcile`), rescanning only roots that moved, then handles the
    /// pending projects (`run_pending`) and calls `changed` once with them;
    /// the app measures those again. Lost events or overflow reconcile at
    /// once after the debounce. A root going offline rescans every root; a
    /// returning one is rescanned alone.
    pub fn watch_scheduled(
        &self,
        progress: Arc<Progress<'static>>,
        changed: Ids,
        pending: Ids,
    ) -> Res<Watcher> {
        let cat = self.clone();
        self.analysis_watching();
        let changes = Arc::new(Mutex::new(Changes::default()));
        let incoming = changes.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let coverage = self.dirty.register()?;
        let (send, recv) = mpsc::sync_channel(1);
        let lost = {
            let (coverage, changes, send) = (coverage.clone(), changes.clone(), send.clone());
            Box::new(move || {
                collect(
                    &coverage,
                    &changes,
                    Err(notify::Error::generic("lost events")),
                );
                let _ = send.try_send(());
            })
        };
        let handle = Watcher {
            stop: stop.clone(),
            _coverage: coverage.clone(),
            lost,
        };
        let callback = coverage.clone();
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
                let mut offline = HashSet::new();
                let mut reconnect = HashSet::new();
                let mut projects: Vec<(PathBuf, String)> = Vec::new();
                let mut projects_at = Instant::now();
                // Prompt catalog rechecks (README, license, submodules).
                let mut recheck = HashSet::<String>::new();
                // Prompt root scans: new folders outside projects, offline roots.
                let mut dirty: Option<Instant> = None;
                let mut scoped = HashSet::<String>::new();
                let mut all = false;
                let mut cause = Cause::default();
                let gap = rescan_gap();
                let mut last_scan: Option<Instant> = None;
                // Roots with other changes outside projects, for the pass.
                let mut deferred = HashSet::<String>::new();
                let mut deferred_all = false;
                // Coverage was lost: reconcile without waiting for the pass,
                // once the watches are back (the next root tick).
                let mut lost: Option<Instant> = None;
                let every = reconcile_interval();
                let mut pass_at = Instant::now() + every;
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
                                    cause = Cause::Offline;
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
                                    cause = Cause::Offline;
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
                    let _ = recv.recv_timeout(Duration::from_millis(80));
                    // Let a burst (a build, a checkout) settle first.
                    let settled = changes.lock().ok().and_then(|mut c| {
                        c.latest
                            .is_some_and(|t| t.elapsed() >= Duration::from_millis(400))
                            .then(|| std::mem::take(&mut *c))
                    });
                    if let Some(c) = settled {
                        cat.trigger(|t| t.batches += 1);
                        if c.everything {
                            // A backend error can also mean a dead subscription.
                            // Re-establish watches on the following root tick.
                            for p in watched.drain() {
                                coverage.set(&p, false);
                                let _ = backend.unwatch(&p);
                            }
                            lost = Some(Instant::now());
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
                            let mut metadata = HashSet::new();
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
                                        if shown_metadata(path, p) {
                                            touched.insert(id.clone());
                                            recheck.insert(id.clone());
                                        } else {
                                            metadata.insert(id.clone());
                                        }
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
                                        let root = cat.visible_roots().ok().and_then(|roots| {
                                            roots
                                                .into_iter()
                                                .filter(|r| p.starts_with(&r.path))
                                                .max_by_key(|r| r.path.as_os_str().len())
                                                .map(|r| r.id)
                                        });
                                        // A folder that appeared may be a new
                                        // project: list it soon.
                                        let folder = fs::symlink_metadata(p)
                                            .is_ok_and(|m| m.is_dir() && !linked(&m));
                                        match root {
                                            Some(id) if folder => {
                                                if dirty.is_none() {
                                                    cause = Cause::Outside;
                                                }
                                                dirty.get_or_insert_with(Instant::now);
                                                scoped.insert(id);
                                            }
                                            Some(id) => {
                                                deferred.insert(id);
                                            }
                                            None => deferred_all = true,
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
                            touched.retain(|id| !metadata.contains(id));
                            // Never weaken a metadata mark to an ordinary one.
                            if !touched.is_empty() {
                                if let Ok(marks) = cat.pending() {
                                    for m in marks {
                                        if m.reason == "metadata" && touched.remove(&m.id) {
                                            metadata.insert(m.id);
                                        }
                                    }
                                }
                            }
                            let mut ids = Vec::new();
                            for (set, reason) in [(touched, "changed"), (metadata, "metadata")] {
                                let set: Vec<String> = set.into_iter().collect();
                                if !set.is_empty() && cat.mark_pending(&set, reason).is_ok() {
                                    ids.extend(set);
                                }
                            }
                            if !ids.is_empty() {
                                cat.trigger(|t| t.marked += ids.len() as u64);
                                pending(ids);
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
                                    // or unreadable: the pass decides.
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
                                            let _ = cat.mark_pending(
                                                std::slice::from_ref(&id),
                                                "metadata",
                                            );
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
                    // tree is rescanned at most once per interval.
                    if dirty.is_some_and(|t| t.elapsed() >= Duration::from_millis(250))
                        && last_scan.is_none_or(|t| t.elapsed() >= gap)
                    {
                        last_scan = Some(Instant::now());
                        cat.trigger(|t| match cause {
                            Cause::Outside => t.scans_outside += 1,
                            Cause::Offline => t.scans_offline += 1,
                        });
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
                                match &target {
                                    Some(id) => {
                                        deferred.remove(id);
                                    }
                                    None => {
                                        deferred.clear();
                                        deferred_all = false;
                                        reconnect.clear();
                                    }
                                }
                                dirty = None;
                                scoped.clear();
                                all = false;
                                projects.clear();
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
                                cat.trigger(|t| t.scans_reconnect += 1);
                                matches!(cat.scan(Some(id.clone()), false, &*progress),
                                    Err(e) if e.starts_with("Catalog busy"))
                            });
                        }
                    }
                    // The scheduled pass, or a prompt reconciliation after
                    // lost events (once their watches are back). A burst
                    // settles into pending marks first, so the pass does not
                    // take an unsettled change for a lost one (for at most
                    // 30 s of continuous writes).
                    let unsettled = changes.lock().is_ok_and(|c| c.latest.is_some());
                    let scheduled = Instant::now() >= pass_at
                        && (!unsettled || pass_at.elapsed() >= Duration::from_secs(30));
                    let lost_due = lost.is_some_and(|t| t.elapsed() >= Duration::from_millis(600));
                    if scheduled || lost_due {
                        let clock = Instant::now();
                        // A waiting prompt scan joins this pass.
                        if dirty.take().is_some() {
                            if all {
                                deferred_all = true;
                            }
                            deferred.extend(scoped.drain());
                            all = false;
                        }
                        let extra: Vec<String> = if deferred_all {
                            cat.visible_roots()
                                .map(|r| r.into_iter().map(|r| r.id).collect())
                                .unwrap_or_default()
                        } else {
                            deferred.iter().cloned().collect()
                        };
                        if !scheduled {
                            cat.trigger(|t| t.scans_lost += 1);
                        }
                        let marked = cat.reconcile(&*progress, &extra);
                        let handled = match marked {
                            Err(e) if e.starts_with("Catalog busy") => false,
                            Err(message) => {
                                progress(ScanEvent {
                                    outcome: ScanOutcome::Partial,
                                    message,
                                    ..Default::default()
                                });
                                true
                            }
                            Ok(ids) => {
                                if !ids.is_empty() {
                                    pending(ids);
                                }
                                true
                            }
                        };
                        if handled {
                            deferred.clear();
                            deferred_all = false;
                            projects.clear();
                            lost = None;
                        }
                        if scheduled {
                            cat.trigger(|t| t.passes += 1);
                            // Busy: check again soon, still reporting what was handled.
                            pass_at = Instant::now()
                                + if handled {
                                    every
                                } else {
                                    Duration::from_secs(2)
                                };
                            match cat.run_pending(&*progress) {
                                Ok(ids) if !ids.is_empty() => {
                                    cat.trigger(|t| {
                                        t.emits += 1;
                                        t.emitted += ids.len() as u64;
                                    });
                                    changed(ids);
                                }
                                Ok(_) => {}
                                Err(_) => pass_at = Instant::now() + Duration::from_secs(2),
                            }
                        } else if !handled {
                            // Busy: try again on the next loop after a short wait.
                            thread::sleep(Duration::from_millis(200));
                        }
                        let ms = clock.elapsed().as_millis() as u64;
                        cat.trigger(|t| t.pass_ms += ms);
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

    #[cfg(windows)]
    #[test]
    fn archive_aside_folders_are_not_new_projects() {
        assert!(super::archive_aside(Path::new(
            r"C:\Projects\.app.archived-0a1b2c3d\app\src"
        )));
        assert!(super::archive_aside(Path::new(
            r"C:\Projects\.app.archived-0a1b2c3d"
        )));
        assert!(!super::archive_aside(Path::new(
            r"C:\Projects\app.archived-0a1b2c3d"
        )));
        assert!(!super::archive_aside(Path::new(
            r"C:\Projects\.app.archived-notanid"
        )));
    }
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
        // A listing hint is not a change: nothing is queued for the pass.
        let changes = Mutex::new(Changes::default());
        collect(&callback, &changes, Ok(hint));
        let c = changes.lock().unwrap();
        assert!(c.touched.is_empty() && c.discovery.is_empty() && c.latest.is_none());
    }
}
