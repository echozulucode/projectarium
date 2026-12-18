use catalog::Catalog;
use model::*;
use std::{fs, path::Path, process::Command};

fn git(path: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_uppercase().starts_with("GIT_") {
            command.env_remove(k);
        }
    }
    let out = command
        .current_dir(path)
        .env("GIT_CONFIG_GLOBAL", path.join(".fixture-empty"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
}
fn init(path: &Path) {
    fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q"]);
    git(path, &["commit", "--allow-empty", "-qm", "initial"]);
}
#[test]
fn immutable_snapshot_and_live_index_lock() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let path = temp.path().join("example");
    init(&path);
    fs::write(path.join("package.json"), "{}").unwrap();
    fs::create_dir(path.join("node_modules")).unwrap();
    fs::write(path.join("node_modules/data"), "first").unwrap();
    let catalog = Catalog::at(temp.path().join("state")).unwrap();
    let id = catalog.add(path.clone(), false, false).unwrap().id;
    catalog.scan(None, false, &|_| {}).unwrap();
    let inspect = || {
        catalog
            .preview(vec![id.clone()], PreviewMode::Artifacts)
            .unwrap()
    };
    let snapshot = inspect();
    let original = serde_json::to_vec(&snapshot).unwrap();
    let first = &snapshot.projects[0];
    assert_eq!(first.inspection.items[0].bytes, Some(5));
    assert!(first.inspection.blockers.is_empty());
    assert_eq!(snapshot.expires - snapshot.checked, 900);
    git(&path, &["add", "node_modules/data"]);
    let fresh = inspect();
    assert_ne!(snapshot.operation_id, fresh.operation_id);
    assert_ne!(first.index_stamp, fresh.projects[0].index_stamp);
    assert_eq!(fresh.projects[0].inspection.items[0].decision, "blocked");
    assert_eq!(original, serde_json::to_vec(&snapshot).unwrap());
    fs::write(path.join(".git/index.lock"), "locked").unwrap();
    let locked = inspect();
    assert!(locked.projects[0].inspection.items.is_empty());
    assert!(locked.projects[0].inspection.blockers[0].contains("index.lock"));
    assert!(catalog
        .preview(vec![path.display().to_string()], PreviewMode::Artifacts)
        .is_err());
    assert!(catalog.preview(vec![id; 33], PreviewMode::Squeaky).is_err());
}
#[test]
fn newly_ignored_ancestor_and_replaced_project_fail_closed() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let parent = temp.path().join("base");
    let nested = parent.join("nested");
    init(&parent);
    init(&nested);
    let catalog = Catalog::at(temp.path().join("state")).unwrap();
    catalog.add(parent.clone(), false, true).unwrap();
    catalog.scan(None, false, &|_| {}).unwrap();
    let id = identity(&nested).unwrap();
    assert!(catalog.assess(&id, 6).is_ok());
    fs::write(parent.join(".gitignore"), "nested/\n").unwrap();
    assert!(catalog.assess(&id, 6).is_err());
    let snapshot = catalog
        .preview(vec![id.clone()], PreviewMode::Squeaky)
        .unwrap();
    assert!(snapshot.projects[0].inspection.items.is_empty());
    assert!(snapshot.projects[0].inspection.blockers[0].contains("visible"));
    fs::rename(&nested, temp.path().join("moved")).unwrap();
    init(&nested);
    assert!(catalog.assess(&id, 6).is_err());
    assert!(!catalog
        .preview(vec![id], PreviewMode::Artifacts)
        .unwrap()
        .projects[0]
        .inspection
        .blockers
        .is_empty());
}

#[cfg(windows)]
mod quarantine_tests {
    use super::*;
    const LOCK: &str = "target/debug/.cargo-lock";

    fn fixture() -> (tempfile::TempDir, Catalog, String, std::path::PathBuf) {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let path = temp.path().join("Disposable & α");
        init(&path);
        fs::write(path.join("Cargo.toml"), "[workspace]\n").unwrap();
        fs::write(path.join(".gitignore"), "target/\n").unwrap();
        git(&path, &["add", "Cargo.toml", ".gitignore"]);
        git(&path, &["commit", "-qm", "context"]);
        fs::create_dir_all(path.join("target/debug")).unwrap();
        fs::write(path.join(LOCK), "").unwrap();
        fs::write(path.join("target/personal.txt"), "unique").unwrap();
        let catalog = Catalog::at(temp.path().join("state")).unwrap();
        let id = catalog.add(path.clone(), false, false).unwrap().id;
        catalog.scan(None, false, &|_| {}).unwrap();
        (temp, catalog, id, path)
    }
    fn reviewed(c: &Catalog, id: &str) -> CleanupReview {
        let draft = c
            .cleanup_options(vec![id.into()], PreviewMode::Artifacts)
            .unwrap();
        assert_eq!(draft.entries.len(), 1, "{:?}", draft.exclusions);
        let selected = draft.entries[0].id.clone();
        assert!(c
            .review_cleanup(draft.operation_id.clone(), vec![])
            .is_err());
        assert!(c
            .review_cleanup(draft.operation_id.clone(), vec![LOCK.into()])
            .is_err());
        c.review_cleanup(draft.operation_id, vec![selected])
            .unwrap()
    }
    #[test]
    fn selected_artifact_only_with_durable_receipt_and_one_use_confirmation() {
        let (_t, c, id, path) = fixture();
        let review = reviewed(&c, &id);
        let op = review.plan.operation_id;
        assert!(c
            .apply_cleanup(op.clone(), "YES".into(), |_, _, _| {})
            .is_err());
        let initial = identity(&path.join(LOCK)).unwrap();
        let result = c
            .apply_cleanup(op.clone(), review.phrase.clone(), |_, _, _| {})
            .unwrap();
        assert_eq!(result.items[0].status, "quarantined", "{result:?}");
        assert_eq!(
            identity(&result.items[0].entry.destination).unwrap(),
            initial
        );
        assert!(!path.join(LOCK).exists());
        assert_eq!(
            fs::read_to_string(path.join("target/personal.txt")).unwrap(),
            "unique"
        );
        let ledger = fs::read_to_string(result.receipt_path).unwrap();
        assert_eq!(ledger.lines().count(), 3);
        assert!(ledger.contains("quarantined"));
        assert!(c.apply_cleanup(op, review.phrase, |_, _, _| {}).is_err());
    }

    #[test]
    fn keep_marker_vetoes_even_a_confirmed_move() {
        let (temp, c, id, path) = fixture();
        let r = reviewed(&c, &id);
        let result = c
            .apply_cleanup(r.plan.operation_id, r.phrase, |_, _, _| {
                fs::write(temp.path().join(".projectarium-keep"), "").unwrap();
            })
            .unwrap();
        assert_eq!(result.items[0].status, "blocked");
        for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
            let plan = c.cleanup_options(vec![id.clone()], mode).unwrap();
            assert!(plan.entries.is_empty());
            assert!(plan
                .exclusions
                .iter()
                .any(|e| e.contains(".projectarium-keep")));
        }
        assert!(path.join(LOCK).exists());
    }
    #[test]
    fn keep_marker_protects_ignored_subtree() {
        let (_temp, c, id, path) = fixture();
        fs::write(path.join("target/.projectarium-keep"), "").unwrap();
        let plan = c.cleanup_options(vec![id], PreviewMode::Artifacts).unwrap();
        assert!(plan.entries.is_empty());
        assert!(path.join(LOCK).exists());
    }
    #[test]
    fn new_file_or_index_drift_invalidates_review() {
        let (_t, c, id, path) = fixture();
        let r = reviewed(&c, &id);
        fs::write(path.join("target/new"), "new").unwrap();
        assert!(c
            .apply_cleanup(r.plan.operation_id, r.phrase, |_, _, _| {})
            .is_err());
        assert!(path.join(LOCK).exists());
        assert_eq!(fs::read_to_string(path.join("target/new")).unwrap(), "new");
        let r = reviewed(&c, &id);
        git(&path, &["add", "-f", "--", LOCK]);
        assert!(c
            .apply_cleanup(r.plan.operation_id, r.phrase, |_, _, _| {})
            .is_err());
        assert!(path.join(LOCK).exists());
    }

    #[test]
    fn partial_move_does_not_overwrite_and_stops() {
        let (_t, c, id, path) = fixture();
        fs::create_dir_all(path.join("target/release")).unwrap();
        fs::write(path.join("target/release/.cargo-lock"), "").unwrap();
        let draft = c.cleanup_options(vec![id], PreviewMode::Artifacts).unwrap();
        assert_eq!(draft.entries.len(), 2);
        let selected = draft.entries.iter().map(|e| e.id.clone()).collect();
        let r = c.review_cleanup(draft.operation_id, selected).unwrap();
        let second = &r.plan.entries[1];
        let receipt = c
            .apply_cleanup(r.plan.operation_id, r.phrase, |n, _, _| {
                if n == 2 {
                    fs::write(&second.destination, "keep").unwrap();
                }
            })
            .unwrap();
        assert_eq!(receipt.items[0].status, "quarantined");
        assert_eq!(receipt.items[1].status, "blocked");
        assert!(second.source.exists());
        assert_eq!(fs::read_to_string(&second.destination).unwrap(), "keep");
    }
}

#[cfg(windows)]
#[test]
fn late_boundary_change_never_moves_the_selected_file() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = tmp.path().join("source");
    init(&root);
    fs::write(root.join("Cargo.toml"), "[workspace]").unwrap();
    git(&root, &["add", "Cargo.toml"]);
    git(&root, &["commit", "-qm", "marker"]);
    fs::create_dir_all(root.join("target/debug")).unwrap();
    let file = root.join("target/debug/.cargo-lock");
    fs::write(&file, "").unwrap();
    let cat = Catalog::at(tmp.path().join("state")).unwrap();
    let id = cat.add(root.clone(), false, false).unwrap().id;
    cat.scan(None, false, &|_| {}).unwrap();
    let draft = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    let r = cat
        .review_cleanup(draft.operation_id, vec![draft.entries[0].id.clone()])
        .unwrap();
    let receipt = cat
        .apply_cleanup(r.plan.operation_id, r.phrase, |_, _, _| {
            fs::create_dir(root.join("target/debug/.git")).unwrap();
        })
        .unwrap();
    assert_eq!(receipt.items[0].status, "blocked");
    assert!(file.exists());
}

#[cfg(windows)]
mod squeaky_tests {
    use super::*;

    // Every protected path has independent evidence. Even the allowed scratch
    // names collide with personal excludes in this fixture.
    const KEPT: &[&str] = &[
        "generated.tmp",        // global only
        "compiler.log",         // .git/info/exclude only
        "nested/scratch.tmp",   // nested negation
        "nested/generated.tmp", // tracked in index
        "old/scratch.tmp",      // in HEAD, staged removal
        "private/build.log",
        ".env",
        "references/copy/scratch.tmp",
    ];

    fn fixture() -> (tempfile::TempDir, Catalog, String, std::path::PathBuf) {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = temp.path().join("Test & β");
        init(&root);
        init(&root.join("references/copy"));
        for p in ["nested", "old", "private"] {
            fs::create_dir(root.join(p)).unwrap();
        }
        let personal = temp.path().join("personal");
        fs::write(&personal, "*.tmp\n").unwrap();
        git(
            &root,
            &["config", "core.excludesFile", personal.to_str().unwrap()],
        );
        fs::write(root.join(".git/info/exclude"), "*.log\n").unwrap();
        fs::write(
            root.join(".gitignore"),
            "/scratch.tmp\nnested/*.tmp\nold/*.tmp\nprivate/*.log\n.env\nreferences/\n",
        )
        .unwrap();
        fs::write(root.join("nested/.gitignore"), "!scratch.tmp\nbuild.log\n").unwrap();
        for rel in KEPT
            .iter()
            .copied()
            .chain(["scratch.tmp", "nested/build.log"])
        {
            fs::write(root.join(rel), rel).unwrap();
        }
        git(
            &root,
            &[
                "add",
                "-f",
                "--",
                ".gitignore",
                "nested/.gitignore",
                "nested/generated.tmp",
                "old/scratch.tmp",
            ],
        );
        git(&root, &["commit", "-qm", "tracked context"]);
        git(&root, &["rm", "--cached", "--", "old/scratch.tmp"]);
        let c = Catalog::at(temp.path().join("state")).unwrap();
        let id = c.add(root.clone(), false, false).unwrap().id;
        c.scan(None, false, &|_| {}).unwrap();
        (temp, c, id, root)
    }

    fn reviewed(c: &Catalog, id: String, root: &Path) -> CleanupReview {
        let draft = c.cleanup_options(vec![id], PreviewMode::Squeaky).unwrap();
        let mut actual = draft
            .entries
            .iter()
            .map(|e| e.source.clone())
            .collect::<Vec<_>>();
        actual.sort();
        assert_eq!(
            actual,
            [root.join("nested/build.log"), root.join("scratch.tmp")],
            "{draft:?}"
        );
        for item in &draft.entries {
            let expected = if item.source.ends_with("scratch.tmp") {
                ".gitignore:1: /scratch.tmp"
            } else {
                "nested/.gitignore:2: build.log"
            };
            assert!(item.reason.contains(expected), "{item:?}");
        }
        c.review_cleanup(
            draft.operation_id,
            draft.entries.iter().map(|e| e.id.clone()).collect(),
        )
        .unwrap()
    }

    #[test]
    fn squeaky_only_selected_local_rules_move_and_head_remains_protected() {
        let (_tmp, c, id, root) = fixture();
        let original_index = fs::read(root.join(".git/index")).unwrap();
        let artifacts = c
            .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
            .unwrap();
        assert!(artifacts.entries.is_empty());
        let review = reviewed(&c, id, &root);
        let receipt = c
            .apply_cleanup(review.plan.operation_id, review.phrase, |_, _, _| {})
            .unwrap();
        assert_eq!(receipt.mode, PreviewMode::Squeaky);
        assert_eq!(receipt.items.len(), 2);
        for item in &receipt.items {
            assert_eq!(item.status, "quarantined", "{receipt:?}");
            assert!(!item.entry.source.exists());
            let source = item
                .entry
                .source
                .strip_prefix(&root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            assert_eq!(fs::read_to_string(&item.entry.destination).unwrap(), source);
        }
        for rel in KEPT {
            assert_eq!(fs::read_to_string(root.join(rel)).unwrap(), *rel);
        }
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), original_index);
        assert!(root.join("references/copy/.git/HEAD").is_file());
    }

    #[test]
    fn squeaky_rule_change_invalidates_whole_review() {
        let (_tmp, c, id, root) = fixture();
        let review = reviewed(&c, id, &root);
        fs::write(root.join("nested/.gitignore"), "!scratch.tmp\n!build.log\n").unwrap();
        assert!(c
            .apply_cleanup(review.plan.operation_id, review.phrase, |_, _, _| {})
            .is_err());
        for entry in review.plan.entries {
            assert!(entry.source.exists());
            assert!(!entry.destination.exists());
        }
    }

    #[test]
    fn squeaky_late_rule_change_stops_after_first_move() {
        let (_tmp, c, id, root) = fixture();
        let review = reviewed(&c, id, &root);
        let second = &review.plan.entries[1];
        let receipt = c
            .apply_cleanup(review.plan.operation_id, review.phrase, |n, _, _| {
                if n == 2 {
                    fs::write(root.join(".gitignore"), "!scratch.tmp\n!nested/build.log\n")
                        .unwrap();
                    fs::write(root.join("nested/.gitignore"), "!scratch.tmp\n!build.log\n")
                        .unwrap();
                }
            })
            .unwrap();
        assert_eq!(receipt.items[0].status, "quarantined");
        assert_eq!(receipt.items[1].status, "blocked");
        assert!(second.source.exists());
        assert!(!second.destination.exists());
    }
}
