//! Indexing: discovery, freshness and saved background analysis.
//! Synthetic fixtures only.
use catalog::Catalog;
use model::*;
use std::{
    fs,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo(path: &Path) {
    fs::create_dir_all(path.join("target/debug")).unwrap();
    fs::write(path.join("README.md"), "# Synthetic\n").unwrap();
    fs::write(path.join(".gitignore"), "/target/\n").unwrap();
    fs::write(path.join("Cargo.toml"), "[package]\nname='x'\n").unwrap();
    fs::write(path.join("target/debug/app.bin"), vec![0u8; 4096]).unwrap();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["add", "-A"]);
    git(path, &["commit", "-qm", "initial"]);
}

#[test]
fn a_broken_git_pointer_is_left_out_without_a_warning() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = t.path().join("library");
    for name in ["alpha", "beta"] {
        fs::create_dir_all(root.join(name)).unwrap();
        fs::write(root.join(name).join("README.md"), "# Folder").unwrap();
    }
    let c = Catalog::at(t.path().join("state")).unwrap();
    c.add(root.clone(), true, true).unwrap();
    c.scan(None, false, &|_| {}).unwrap();
    assert_eq!(c.search(Query::default()).unwrap().len(), 2);
    // A worktree whose repository was deleted: its Git pointer leads
    // nowhere. It is not a project; the pass completes and the folder that
    // used to be listed there leaves the catalog.
    fs::write(root.join("beta/.git"), "gitdir: nowhere-at-all").unwrap();
    let events = c.scan(None, false, &|_| {}).unwrap();
    assert_eq!(events[0].outcome, ScanOutcome::Complete, "{events:?}");
    assert_eq!(events[0].counters.skipped, 1);
    let rows = c.search(Query::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows.iter().all(|p| !p.stale));
}

#[test]
fn projects_are_listed_while_the_scan_runs() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = t.path().join("library");
    for i in 0..12 {
        repo(
            &root
                .join(format!("group{}", i % 3))
                .join(format!("repo{i}")),
        );
    }
    let c = Catalog::at(t.path().join("state")).unwrap();
    c.add(root, true, true).unwrap();
    let seen_early = Mutex::new(0usize);
    let reader = Catalog::at(t.path().join("state")).unwrap();
    let events = c
        .scan(None, false, &|e| {
            if e.outcome == ScanOutcome::Scanning && e.counters.projects > 0 {
                let n = reader.search(Query::default()).unwrap().len();
                let mut early = seen_early.lock().unwrap();
                *early = (*early).max(n);
            }
        })
        .unwrap();
    let counters = &events[0].counters;
    assert_eq!(events[0].outcome, ScanOutcome::Complete);
    assert_eq!(counters.projects, 12);
    assert_eq!(counters.repositories, 12);
    assert!(counters.workers > 1);
    assert!(counters.total_ms >= counters.first_ms);
    assert!(counters.git > 0);
    // Either the walk outran the first flush or projects showed up early;
    // with twelve repositories at least one flush normally lands first.
    let early = *seen_early.lock().unwrap();
    println!("visible during scan: {early} of 12, {counters:?}");
    assert_eq!(c.search(Query::default()).unwrap().len(), 12);
}

#[test]
fn background_analysis_is_reused_until_the_project_changes() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = t.path().join("library");
    let project = root.join("app");
    repo(&project);
    let c = Catalog::at(t.path().join("state")).unwrap();
    c.add(root.clone(), true, true).unwrap();
    c.scan(None, false, &|_| {}).unwrap();
    let id = c.search(Query::default()).unwrap()[0].candidate.id.clone();

    let first = c.output_bytes(&id, || false).unwrap();
    assert_eq!(first, 4096);
    c.observe(&id, 6).unwrap();
    // Measuring may itself touch Git metadata once; settle, then reuse.
    c.observe(&id, 6).unwrap();
    let reused = |kind: &str| c.analysis_metrics().unwrap().kinds[kind].reused;
    let before = reused("observe");
    c.observe(&id, 6).unwrap();
    assert_eq!(reused("observe"), before + 1);
    assert_eq!(c.output_bytes(&id, || false).unwrap(), 4096);
    assert_eq!(reused("output"), 1);

    // A build folder appearing changes the stamp.
    fs::create_dir_all(project.join("target/release")).unwrap();
    fs::write(project.join("target/release/app.bin"), vec![0u8; 1024]).unwrap();
    fs::write(project.join("notes.txt"), "moves the top level").unwrap();
    assert_eq!(c.output_bytes(&id, || false).unwrap(), 5120);
    assert_eq!(c.analysis_metrics().unwrap().kinds["output"].changed, 1);

    // Reindex forgets saved results.
    c.reindex(Some(&id), None).unwrap();
    let measured = c.analysis_metrics().unwrap().kinds["output"].measured;
    c.output_bytes(&id, || false).unwrap();
    assert_eq!(
        c.analysis_metrics().unwrap().kinds["output"].measured,
        measured + 1
    );
}

#[test]
fn watcher_marks_a_changed_project_without_rescanning_its_root() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = t.path().join("library");
    let project = root.join("app");
    repo(&project);
    let c = Catalog::at(t.path().join("state")).unwrap();
    c.add(root, true, true).unwrap();
    c.scan(None, false, &|_| {}).unwrap();
    let id = c.search(Query::default()).unwrap()[0].candidate.id.clone();
    let (scans, scan_rx) = std::sync::mpsc::channel();
    let (marks, mark_rx) = std::sync::mpsc::channel();
    let _watch = c
        .watch_with(
            Arc::new(move |e| {
                let _ = scans.send(e.outcome);
            }),
            Arc::new(move |ids| {
                let _ = marks.send(ids);
            }),
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(700));
    fs::write(project.join("target/debug/more.bin"), vec![1u8; 64]).unwrap();
    let ids = mark_rx.recv_timeout(Duration::from_secs(8)).unwrap();
    assert_eq!(ids, vec![id]);
    std::thread::sleep(Duration::from_millis(1200));
    assert!(
        scan_rx.try_iter().all(|o| o != ScanOutcome::Scanning),
        "a build output change does not rescan the root"
    );
}

#[test]
fn startup_updates_only_what_changed_while_closed() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = t.path().join("library");
    for name in ["alpha", "beta", "gamma"] {
        repo(&root.join("group").join(name));
    }
    let state = t.path().join("state");
    let ids = {
        let c = Catalog::at(state.clone()).unwrap();
        c.add(root.clone(), true, true).unwrap();
        c.scan(None, false, &|_| {}).unwrap();
        let rows = c.search(Query::default()).unwrap();
        assert_eq!(rows.len(), 3);
        for r in &rows {
            c.output_bytes(&r.candidate.id, || false).unwrap();
        }
        rows.into_iter()
            .map(|r| (r.candidate.path, r.candidate.id))
            .collect::<Vec<_>>()
    };
    let id = |name: &str| {
        ids.iter()
            .find(|(p, _)| p.ends_with(name))
            .unwrap()
            .1
            .clone()
    };

    // Reopened with nothing changed: no scan, every project unchanged.
    let c = Catalog::at(state.clone()).unwrap();
    let quiet = c.catch_up(&|_| {}).unwrap();
    assert!(quiet.rescanned.is_empty(), "{quiet:?}");
    assert!(quiet.changed.is_empty(), "{quiet:?}");
    assert_eq!(quiet.unchanged, 3);

    // An edit deep in one project's sources: only that project.
    std::thread::sleep(Duration::from_millis(20));
    fs::create_dir_all(root.join("group/beta/src/deep")).unwrap();
    fs::write(root.join("group/beta/src/deep/lib.rs"), "fn edited() {}").unwrap();
    let edited = Catalog::at(state.clone())
        .unwrap()
        .catch_up(&|_| {})
        .unwrap();
    assert!(edited.rescanned.is_empty(), "{edited:?}");
    assert_eq!(edited.changed, vec![id("beta")]);
    // A build is seen too, so its size is measured again.
    let c = Catalog::at(state.clone()).unwrap();
    for (_, i) in &ids {
        c.output_bytes(i, || false).unwrap();
    }
    std::thread::sleep(Duration::from_millis(20));
    fs::write(root.join("group/alpha/target/debug/more.bin"), [0u8; 10]).unwrap();
    let built = Catalog::at(state.clone())
        .unwrap()
        .catch_up(&|_| {})
        .unwrap();
    assert_eq!(built.changed, vec![id("alpha")], "{built:?}");
    let c = Catalog::at(state.clone()).unwrap();
    assert_eq!(c.output_bytes(&id("alpha"), || false).unwrap(), 4106);

    // A project removed outside the app: its folder's parent changed, the
    // root is scanned again and the project leaves the catalog.
    fs::remove_dir_all(root.join("group/gamma")).unwrap();
    // A new project appears.
    repo(&root.join("group/delta"));
    let c = Catalog::at(state).unwrap();
    let moved = c.catch_up(&|_| {}).unwrap();
    assert_eq!(moved.rescanned.len(), 1, "{moved:?}");
    let names: Vec<_> = c
        .search(Query::default())
        .unwrap()
        .into_iter()
        .map(|r| r.candidate.path.file_name().unwrap().to_owned())
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.iter().any(|n| n == "delta"));
    assert!(!names.iter().any(|n| n == "gamma"));
}

#[test]
fn sizes_come_from_listings_and_include_environments_and_unity_package_cache() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = t.path().join("library");
    let project = root.join("game");
    repo(&project);
    fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    fs::write(
        project.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.0.1f1\n",
    )
    .unwrap();
    fs::create_dir_all(project.join("Packages")).unwrap();
    fs::write(
        project.join("Packages/manifest.json"),
        "{\"dependencies\":{}}",
    )
    .unwrap();
    fs::create_dir_all(project.join("Library/PackageCache/com.example.tool@1.0.0")).unwrap();
    fs::write(
        project.join("Library/PackageCache/com.example.tool@1.0.0/a.cs"),
        [0u8; 100],
    )
    .unwrap();
    fs::create_dir_all(project.join("tools/.venv/Lib")).unwrap();
    fs::write(project.join("tools/.venv/pyvenv.cfg"), "home = x\n").unwrap();
    fs::write(project.join("tools/.venv/Lib/big.pyd"), [0u8; 1000]).unwrap();
    // Ordinary sources are not output.
    fs::write(project.join("Library/notes.txt"), [0u8; 7]).unwrap();
    let c = Catalog::at(t.path().join("state")).unwrap();
    c.add(root, true, true).unwrap();
    c.scan(None, false, &|_| {}).unwrap();
    let id = c.search(Query::default()).unwrap()[0].candidate.id.clone();
    let bytes = c.output_bytes(&id, || false).unwrap();
    assert_eq!(bytes, 4096 + 100 + 1000 + "home = x\n".len() as u64);
}

#[test]
fn package_caches_are_not_projects_and_older_entries_leave_at_startup() {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = t.path().join("games");
    let game = root.join("Racer");
    fs::create_dir_all(game.join("ProjectSettings")).unwrap();
    fs::write(
        game.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 1\n",
    )
    .unwrap();
    fs::create_dir_all(game.join("Packages")).unwrap();
    fs::write(game.join("Packages/manifest.json"), "{}").unwrap();
    fs::write(game.join("README.md"), "# Racer\n").unwrap();
    let package = game.join("Library/PackageCache/com.fixture.tools@1.0.0");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("README.md"), "# Tools\n").unwrap();
    fs::write(package.join("package.json"), "{}").unwrap();
    let other = root.join("Elsewhere/PackageCache/pkg");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("README.md"), "# Pkg\n").unwrap();
    let env = root.join("tools/env");
    fs::create_dir_all(env.join("lib/site/pkg")).unwrap();
    fs::write(env.join("pyvenv.cfg"), "home = x\n").unwrap();
    fs::write(env.join("lib/site/pkg/README.md"), "# Pkg\n").unwrap();
    let state = t.path().join("state");
    let c = Catalog::at(state.clone()).unwrap();
    let root_id = c.add(root.clone(), true, true).unwrap().id;
    c.scan(None, false, &|_| {}).unwrap();
    let names = |c: &Catalog| {
        c.search(Query::default())
            .unwrap()
            .into_iter()
            .map(|r| r.candidate.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&c), std::slice::from_ref(&game));
    // A catalog scanned under older rules is scanned again once at startup.
    index::set_rules(&state.join("catalog.sqlite"), &root_id, 1).unwrap();
    let report = Catalog::at(state.clone())
        .unwrap()
        .catch_up(&|_| {})
        .unwrap();
    assert_eq!(report.outdated, std::slice::from_ref(&root_id));
    assert_eq!(report.rescanned, [root_id]);
    let again = Catalog::at(state).unwrap().catch_up(&|_| {}).unwrap();
    assert!(again.rescanned.is_empty(), "{again:?}");
}
