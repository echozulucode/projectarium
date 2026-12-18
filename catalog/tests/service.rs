use catalog::Catalog;
use model::*;
use std::{fs, sync::Arc, time::Duration};

#[test]
fn cancellation_readers_and_replaced_root() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let path = t.path().join("Résumé & notes");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("README.md"), "first").unwrap();
    let c = Catalog::at(t.path().join("state")).unwrap();
    let r = c.add(path.clone(), true, false).unwrap();
    assert!(c.add(t.path().to_owned(), false, false).is_err());
    assert!(c
        .add(path.ancestors().last().unwrap().into(), false, false)
        .is_err());
    c.scan(None, false, &|_| {}).unwrap();
    let id = c.search(Query::default()).unwrap()[0].candidate.id.clone();
    assert_eq!(c.folder(&id).unwrap(), r.path);
    let events = c
        .scan(None, false, &|event| {
            if event.outcome == ScanOutcome::Scanning {
                let second = Catalog::at(t.path().join("state")).unwrap();
                assert!(second.search(Query::default()).unwrap()[0].stale);
                assert!(c.forget(&r.id).is_err());
                c.cancel();
            }
        })
        .unwrap();
    assert_eq!(events[0].outcome, ScanOutcome::Canceled);
    assert_eq!(c.roots().unwrap()[0].generation, 1);
    assert!(c.folder(&id).is_err());
    fs::rename(&path, t.path().join("disconnected")).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(
        c.scan(None, false, &|_| {}).unwrap()[0].outcome,
        ScanOutcome::Unavailable
    );
    assert!(c.detail(&id).unwrap().project.stale);
    c.forget(&r.id).unwrap();
    assert!(c.search(Query::default()).unwrap().is_empty());
}

#[test]
fn watch_reconciles_rename_and_metadata() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let path = t.path().join("library");
    let project = path.join("one");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("README.md"), "before").unwrap();
    let c = Catalog::at(t.path().join("state")).unwrap();
    c.add(path.clone(), true, false).unwrap();
    c.scan(None, false, &|_| {}).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let _watch = c
        .watch(Arc::new(move |e| {
            if e.outcome == ScanOutcome::Complete {
                tx.send(e).unwrap()
            }
        }))
        .unwrap();
    std::thread::sleep(Duration::from_millis(700));
    let start = std::time::Instant::now();
    fs::write(project.join("README.md"), "after edit").unwrap();
    let event = rx.recv_timeout(Duration::from_secs(8)).unwrap();
    println!("watch edit {:?}", start.elapsed());
    assert_eq!(event.counters.readmes, 1);
    fs::rename(&project, path.join("renamed")).unwrap();
    rx.recv_timeout(Duration::from_secs(8)).unwrap();
    let result = c
        .search(Query {
            text: "after".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(result[0].candidate.path.ends_with("renamed"));
}

#[cfg(windows)]
#[test]
fn protected_roots_are_never_published_or_reopened() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let home = t.path().join("state");
    let c = Catalog::at(home.clone()).unwrap();
    let base = t.path().join("library");
    let visible = base.join("Windows");
    let private = base.join(".ssh/private");
    let dependency = base.join("vendor/repo");
    for project in [&visible, &private, &dependency] {
        fs::create_dir_all(project).unwrap();
        fs::write(project.join("README.md"), "synthetic").unwrap();
    }
    assert!(c.add(private.clone(), true, true).is_err());
    assert!(c.add(dependency, true, true).is_err());
    let root = c.add(base, true, true).unwrap();
    c.scan(None, false, &|_| {}).unwrap();
    let rows = c.search(Query::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].candidate.path, visible);
    // Simulate an old catalog after a formerly allowed root became protected.
    let id = &rows[0].candidate.id;
    let mut old = root;
    old.path = private;
    fs::write(home.join("roots.json"), serde_json::to_vec(&[old]).unwrap()).unwrap();
    assert!(c.roots().unwrap().is_empty());
    assert!(c.search(Query::default()).unwrap().is_empty());
    assert!(c.detail(id).is_err());
    assert!(c.observe(id, 6).is_err());
    assert!(c.archive_summary(id).is_err());
    assert!(c
        .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
        .is_err());
}

#[test]
fn retry_one_unavailable_root_does_not_advance_its_neighbors() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let c = Catalog::at(t.path().join("state")).unwrap();
    let mut ids = vec![];
    for name in ["Alpha", "Beta", "Gamma"] {
        let path = t.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("README.md"), name).unwrap();
        ids.push(c.add(path, true, false).unwrap().id);
    }
    c.scan(None, false, &|_| {}).unwrap();
    let path = t.path().join("Beta");
    let away = t.path().join("offline");
    fs::rename(&path, &away).unwrap();
    let retry = || c.scan(Some(ids[1].clone()), false, &|_| {}).unwrap();
    assert_eq!(retry()[0].outcome, ScanOutcome::Unavailable);
    assert!(c.detail(&ids[1]).unwrap().project.stale);
    fs::rename(away, path).unwrap();
    assert_eq!(retry()[0].outcome, ScanOutcome::Complete);
    for state in c.roots().unwrap() {
        assert_eq!(
            state.generation,
            if state.root.id == ids[1] { 2 } else { 1 }
        );
        assert!(!c.detail(&state.root.id).unwrap().project.stale);
    }
}

#[test]
fn watcher_reconnect_only_refreshes_the_returning_root() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let cat = Catalog::at(t.path().join("state")).unwrap();
    let drive = t.path().join("drive");
    let local = t.path().join("local");
    for path in [&drive, &local] {
        fs::create_dir(path).unwrap();
        fs::write(path.join("README.md"), "sample").unwrap();
        cat.add(path.clone(), true, false).unwrap();
    }
    cat.scan(None, false, &|_| {}).unwrap();
    let id = identity(&drive).unwrap();
    let away = t.path().join("away");
    fs::rename(&drive, &away).unwrap();
    let (send, rx) = std::sync::mpsc::channel();
    let _watch = cat
        .watch(Arc::new(move |e| {
            if matches!(e.outcome, ScanOutcome::Unavailable | ScanOutcome::Complete) {
                let _ = send.send(e);
            }
        }))
        .unwrap();
    let timeout = Duration::from_secs(8);
    let initial = [
        rx.recv_timeout(timeout).unwrap(),
        rx.recv_timeout(timeout).unwrap(),
    ];
    assert!(initial
        .iter()
        .any(|e| e.root == id && e.outcome == ScanOutcome::Unavailable));
    let generation = || {
        cat.roots()
            .unwrap()
            .into_iter()
            .find(|s| s.root.path == local)
            .unwrap()
            .generation
    };
    let before = generation();
    fs::rename(away, &drive).unwrap();
    let event = rx.recv_timeout(timeout).unwrap();
    assert_eq!(event.root, id);
    assert_eq!(event.outcome, ScanOutcome::Complete);
    assert!(!cat.detail(&id).unwrap().project.stale);
    assert_eq!(generation(), before);
}
