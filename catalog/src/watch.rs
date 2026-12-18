use super::*;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use std::{
    collections::HashSet,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub struct Watcher(Arc<AtomicBool>);
impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release)
    }
}

// The queue stores one dirty bit. Rename, dropped events and overflow all request
// reconciliation, never a removal inferred from a file event.
fn relevant(event: notify::Result<Event>) -> bool {
    let Ok(e) = event else { return true };
    if e.need_rescan() {
        return true;
    }
    if !e.paths.is_empty() && e.paths.iter().all(|p| locations::sensitive(p)) {
        return false;
    }
    match e.kind {
        EventKind::Access(_) => false,
        // Windows reports directory timestamp hints even while enumerating a
        // reference checkout. Retain file events, unknown paths, reparse points,
        // creates, removals, renames and overflow. Periodic reconciliation still
        // covers dropped notifications and directory permission changes.
        EventKind::Modify(notify::event::ModifyKind::Any) => {
            e.paths.is_empty()
                || e.paths
                    .iter()
                    .any(|p| !fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !linked(&m)))
        }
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

impl Catalog {
    pub fn watch(&self, progress: Arc<Progress<'static>>) -> Res<Watcher> {
        let cat = self.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let handle = Watcher(stop.clone());
        let (send, recv) = mpsc::sync_channel(1);
        let mut backend = RecommendedWatcher::new(
            move |e| {
                if relevant(e) {
                    let _ = send.try_send(());
                }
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
                                }
                                offline = missing;
                            }
                            watched.retain(|p| {
                                if paths.contains(p) {
                                    true
                                } else {
                                    let _ = backend.unwatch(p);
                                    dirty = Some(Instant::now());
                                    false
                                }
                            });
                            for p in paths {
                                if !watched.contains(&p)
                                    && backend.watch(&p, RecursiveMode::Recursive).is_ok()
                                {
                                    watched.insert(p);
                                }
                            }
                        }
                    }
                    if Instant::now() >= reconcile {
                        dirty.get_or_insert_with(Instant::now);
                        reconcile = Instant::now() + Duration::from_secs(900);
                    }
                    if recv.recv_timeout(Duration::from_millis(80)).is_ok() {
                        dirty.get_or_insert_with(Instant::now);
                    }
                    if dirty.is_some_and(|t| t.elapsed() >= Duration::from_millis(250)) {
                        match cat.scan(None, false, &*progress) {
                            Err(e) if e.starts_with("Catalog busy") => dirty = Some(Instant::now()),
                            Err(message) => {
                                progress(ScanEvent {
                                    outcome: ScanOutcome::Partial,
                                    message,
                                    ..Default::default()
                                });
                                dirty = None
                            }
                            Ok(_) => {
                                dirty = None;
                                reconnect.clear();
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
    assert!(relevant(Ok(overflow)));
    assert!(relevant(Err(notify::Error::generic("lost events"))));
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{ModifyKind, RemoveKind};
    #[test]
    fn directory_timestamp_hints_do_not_dismiss_a_preview() {
        let root = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let file = root.path().join(".gitignore");
        fs::write(&file, "reference/").unwrap();
        let change = Event::new(EventKind::Modify(ModifyKind::Any));
        assert!(!relevant(Ok(change.clone().add_path(root.path().into()))));
        assert!(relevant(Ok(change.clone().add_path(file))));
        assert!(relevant(Ok(change.add_path(root.path().join("missing")))));
        assert!(relevant(Ok(Event::new(EventKind::Remove(
            RemoveKind::Folder
        ))
        .add_path(root.path().into()))));
    }
}
