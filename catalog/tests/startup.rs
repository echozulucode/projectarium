//! Startup compares only saved analysis and treats dependency trees as units.
use catalog::Catalog;
use model::{fixture_base, identity};
use std::fs;

#[test]
fn startup_distinguishes_unsized_projects_and_omits_package_names() {
    let t = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = t.path().join("work");
    let app = root.join("app");
    let fresh = root.join("fresh");
    for path in [&app, &fresh] {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join("package.json"), "{}").unwrap();
        fs::write(path.join("README.md"), "# Sample").unwrap();
    }
    init(&app);
    let package = app.join("node_modules/dependency_name");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("index.js"), "export default 1").unwrap();
    let state = t.path().join("state");
    let cat = Catalog::at(state.clone()).unwrap();
    cat.add(root, true, false).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    let id = identity(&app).unwrap();
    cat.output_bytes(&id, || false).unwrap();
    let db = state.join("catalog.sqlite");
    index::cache_put(
        &db,
        &identity(&fresh).unwrap(),
        "cleanup-1-Artifacts",
        &index::Cached {
            stamp: "policy".into(),
            measured: 0,
            ms: 0,
            value: "{}".into(),
        },
    )
    .unwrap();
    let saved = index::cache_stamps(&db).unwrap();
    assert_eq!(saved.len(), 1);
    assert!(saved[&id]
        .iter()
        .all(|s| s.contains("node_modules") && !s.contains("dependency_name")));
    drop(cat);
    let report = Catalog::at(state).unwrap().catch_up(&|_| {}).unwrap();
    assert!(
        report.changed.is_empty() && report.rescanned.is_empty(),
        "{report:?}"
    );
    assert_eq!((report.unchanged, report.unstamped), (1, 1));
    assert!(
        report.load_ms
            + report.roots_ms
            + report.scan_ms
            + report.stamps_ms
            + report.compare_ms
            + report.refresh_ms
            <= report.ms
    );
}

fn init(app: &std::path::Path) {
    let mut git = std::process::Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
            git.env_remove(key);
        }
    }
    assert!(git
        .current_dir(app)
        .env("GIT_CONFIG_GLOBAL", app.join("fixture-empty"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["init", "-q", "-b", "main"])
        .status()
        .unwrap()
        .success());
}

#[test]
fn sole_git_root_compares_stamps_until_the_git_boundary_changes() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let app = temp.path().join("app");
    let state = temp.path().join("state");
    fs::create_dir_all(app.join("src")).unwrap();
    fs::write(app.join("src/demo.rs"), "fn a() {}").unwrap();
    init(&app);
    let cat = Catalog::at(state.clone()).unwrap();
    let root = cat.add(app.clone(), false, false).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    cat.output_bytes(&root.id, || false).unwrap();
    drop(cat);

    let restart = || {
        Catalog::at(state.clone())
            .unwrap()
            .catch_up(&|_| {})
            .unwrap()
    };
    let quiet = restart();
    eprintln!(
        "Unchanged sole Git checkout {} ms, scan {} ms",
        quiet.ms, quiet.scan_ms
    );
    assert!(quiet.rescanned.is_empty(), "{quiet:?}");
    assert_eq!(quiet.unchanged, 1);
    fs::write(app.join("src/demo.rs"), "fn edited() {}").unwrap();
    let edited = restart();
    assert!(edited.rescanned.is_empty(), "{edited:?}");
    assert_eq!(edited.changed, std::slice::from_ref(&root.id));
    fs::rename(app.join(".git"), temp.path().join("old")).unwrap();
    init(&app);
    assert_eq!(restart().rescanned, std::slice::from_ref(&root.id));
    fs::rename(app.join(".git"), temp.path().join("replacement")).unwrap();
    assert_eq!(restart().rescanned, [root.id]);
}
#[test]
fn sole_git_root_keeps_nested_discovery_after_restart() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let app = temp.path().join("app");
    let state = temp.path().join("state");
    fs::create_dir_all(&app).unwrap();
    init(&app);
    let cat = Catalog::at(state.clone()).unwrap();
    let root = cat.add(app.clone(), false, true).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    drop(cat);
    fs::create_dir_all(app.join("child")).unwrap();
    init(&app.join("child"));
    let cat = Catalog::at(state).unwrap();
    let report = cat.catch_up(&|_| {}).unwrap();
    assert_eq!(report.rescanned, [root.id]);
    assert_eq!(cat.search(model::Query::default()).unwrap().len(), 2);
}

#[test]
fn an_offline_edit_is_reported_when_its_root_is_rescanned() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = temp.path().join("work");
    let app = root.join("app");
    fs::create_dir_all(app.join("src")).unwrap();
    fs::write(app.join("src/demo.rs"), "fn a() {}").unwrap();
    init(&app);
    let state = temp.path().join("state");
    let cat = Catalog::at(state.clone()).unwrap();
    let added = cat.add(root.clone(), true, false).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    let id = identity(&app).unwrap();
    cat.output_bytes(&id, || false).unwrap();
    drop(cat);
    // While closed: an edit in the project and a new folder project beside
    // it, which moves the root folder and rescans the root.
    fs::write(app.join("src/demo.rs"), "fn edited() {}").unwrap();
    fs::create_dir_all(root.join("notes")).unwrap();
    fs::write(root.join("notes/README.md"), "# Notes").unwrap();
    let report = Catalog::at(state).unwrap().catch_up(&|_| {}).unwrap();
    assert_eq!(report.rescanned, [added.id]);
    assert_eq!(report.changed, [id], "{report:?}");
}
