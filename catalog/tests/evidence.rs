use catalog::Catalog;
use model::*;
use std::{fs, path::Path, process::Command};

/// PA-I72: a change after review stops the affected items on their own.
/// Either the run is refused, or every changed item reports a problem.
fn stopped(result: Result<model::ActionReceipt, String>) -> bool {
    match result {
        Err(_) => true,
        Ok(r) => r
            .items
            .iter()
            .any(|i| matches!(i.status.as_str(), "blocked" | "partial")),
    }
}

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
        // target is moved as one folder.
        let initial = identity(&path.join("target")).unwrap();
        let result = c
            .apply_cleanup(op.clone(), review.phrase.clone(), |_, _, _| {})
            .unwrap();
        assert_eq!(result.items[0].status, "quarantined", "{result:?}");
        assert_eq!(
            identity(&result.items[0].entry.destination).unwrap(),
            initial
        );
        assert!(!path.join("target").exists());
        let e = &result.items[0].entry;
        // A quarantined folder opens at the folder itself.
        assert_eq!(
            c.cleanup_folder(&op, &e.id, &e.object_id).unwrap(),
            e.destination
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
    fn index_drift_invalidates_review_but_a_tool_write_is_part_of_the_folder() {
        let (_t, c, id, path) = fixture();
        let r = reviewed(&c, &id);
        git(&path, &["add", "-f", "--", LOCK]);
        assert!(super::stopped(c.apply_cleanup(
            r.plan.operation_id,
            r.phrase,
            |_, _, _| {}
        )));
        assert!(path.join(LOCK).exists());
        git(&path, &["rm", "-q", "--cached", "--", LOCK]);
        // PA-I71: the build tool writes inside its own folder after the
        // review. It is still the same recognized folder, so it is moved
        // whole, including the new file.
        let r = reviewed(&c, &id);
        fs::write(path.join("target/new"), "new").unwrap();
        c.apply_cleanup(r.plan.operation_id, r.phrase, |_, _, _| {})
            .unwrap();
        assert!(!path.join("target").exists());
    }

    #[test]
    fn partial_move_does_not_overwrite_and_stops() {
        let (_t, c, id, path) = fixture();
        // A second whole folder: a Python environment beside target.
        fs::create_dir_all(path.join(".venv")).unwrap();
        fs::write(path.join(".venv/pyvenv.cfg"), "version = 3.12.1\n").unwrap();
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
        assert_eq!(c.cleanup_history().unwrap().moves.len(), 1);
        assert!(c
            .cleanup_folder(&receipt.operation_id, &second.id, &second.object_id)
            .is_err());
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
        "secrets/build.log",    // private-looking folder
        ".env",
        "references/copy/scratch.tmp",
    ];

    fn fixture() -> (tempfile::TempDir, Catalog, String, std::path::PathBuf) {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = temp.path().join("Test & β");
        init(&root);
        init(&root.join("references/copy"));
        for p in ["nested", "old", "secrets"] {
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
            "/scratch.tmp\nnested/*.tmp\nold/*.tmp\nsecrets/*.log\n.env\nreferences/\n",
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
    fn squeaky_rule_change_keeps_only_the_files_it_unignores() {
        let (_tmp, c, id, root) = fixture();
        let review = reviewed(&c, id, &root);
        fs::write(root.join("nested/.gitignore"), "!scratch.tmp\n!build.log\n").unwrap();
        assert!(super::stopped(c.apply_cleanup(
            review.plan.operation_id,
            review.phrase,
            |_, _, _| {}
        )));
        // PA-I72: only the files the new rule keeps stay; the others go.
        for entry in review.plan.entries {
            let kept = entry.source.starts_with(root.join("nested"))
                && (entry.source.ends_with("scratch.tmp") || entry.source.ends_with("build.log"));
            if kept {
                assert!(entry.source.exists() && !entry.destination.exists());
            }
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

#[cfg(windows)]
mod folder_cleanup {
    use super::*;
    fn fixture(committed: bool) -> (tempfile::TempDir, Catalog, String, std::path::PathBuf) {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let path = temp.path().join("Studio λ");
        fs::create_dir_all(path.join("node_modules/demo")).unwrap();
        fs::create_dir_all(path.join(".venv/Scripts")).unwrap();
        fs::create_dir_all(path.join(".venv/Lib/site-packages")).unwrap();
        fs::write(
            path.join(".venv/pyvenv.cfg"),
            "home = C:\\Python312\ninclude-system-site-packages = false\nversion = 3.12.1\n",
        )
        .unwrap();
        fs::write(path.join(".venv/Scripts/python.exe"), b"MZfixture").unwrap();
        fs::write(
            path.join("package.json"),
            r#"{"name":"studio","dependencies":{"demo":"1.0.0"}}"#,
        )
        .unwrap();
        fs::write(path.join("node_modules/.package-lock.json"),r#"{"name":"studio","requires":true,"lockfileVersion":3,"packages":{"node_modules/demo":{"version":"1.0.0"}}}"#).unwrap();
        fs::write(
            path.join("node_modules/demo/package.json"),
            r#"{"name":"demo","version":"1.0.0","main":"index.js"}"#,
        )
        .unwrap();
        fs::write(path.join("node_modules/demo/index.js"), "export default 1").unwrap();
        fs::write(
            path.join(".gitignore"),
            "/node_modules/\n/.venv/\n/target/\n",
        )
        .unwrap();
        fs::write(path.join("draft.txt"), "work").unwrap();
        git(&path, &["init", "-q", "-b", "main"]);
        if committed {
            git(&path, &["add", "package.json", ".gitignore"]);
            git(&path, &["commit", "-qm", "baseline"]);
        }
        let cat = Catalog::at(temp.path().join("state")).unwrap();
        let id = cat.add(path.clone(), false, false).unwrap().id;
        cat.scan(None, false, &|_| {}).unwrap();
        (temp, cat, id, path)
    }
    #[test]
    fn permanent_cleanup_requires_exact_fresh_confirmation_and_protects_the_project() {
        let (_temp, cat, id, path) = fixture(false);
        let draft = cat
            .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
            .unwrap();
        let entry = draft
            .entries
            .iter()
            .find(|e| e.source.ends_with("node_modules"))
            .unwrap();
        let submit = |ids, confirmed| {
            cat.delete_artifacts(
                draft.operation_id.clone(),
                ids,
                confirmed,
                None,
                |_, _, _| {},
            )
        };
        let selected = vec![entry.id.clone()];
        assert!(submit(selected.clone(), false).is_err());
        assert!(submit(vec![id.clone()], true).is_err());
        assert!(submit(vec![entry.id.clone(), entry.id.clone()], true).is_err());
        assert!(entry.source.exists());
        let receipt = submit(selected.clone(), true).unwrap();
        assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
        assert_eq!(receipt.items[0].deleted_bytes, entry.bytes);
        assert!(!entry.source.exists() && !entry.destination.exists());
        assert!(path.join(".git").is_dir() && path.join(".venv").exists());
        assert!(submit(selected, true).is_err());
        let next = cat
            .cleanup_options(vec![id], PreviewMode::Artifacts)
            .unwrap();
        // A keep marker added after the review still protects the folder.
        fs::write(path.join(".venv/.projectarium-keep"), "").unwrap();
        assert!(super::stopped(cat.delete_artifacts(
            next.operation_id,
            vec![next.entries[0].id.clone()],
            true,
            None,
            |_, _, _| {}
        )));
        assert!(path.join(".venv/.projectarium-keep").exists());
    }

    #[test]
    fn permanent_cleanup_stops_only_the_item_that_became_tracked_or_locked() {
        for change in ["tracked", "hardlink", "replacement", "locked"] {
            use std::os::windows::fs::OpenOptionsExt;
            let (_temp, cat, id, path) = fixture(true);
            let plan = cat
                .cleanup_options(vec![id], PreviewMode::Artifacts)
                .unwrap();
            let selected = plan.entries.iter().map(|e| e.id.clone()).collect();
            let relative = if plan.entries[0].source.ends_with("node_modules") {
                "node_modules/demo/index.js"
            } else {
                ".venv/Scripts/python.exe"
            };
            let file = path.join(relative);
            let lock = std::cell::RefCell::new(None);
            let receipt = cat
                .delete_artifacts(plan.operation_id, selected, true, None, |n, _, _| {
                    if n != 1 {
                        return;
                    }
                    match change {
                        "tracked" => git(&path, &["add", "-f", relative]),
                        "hardlink" => fs::hard_link(&file, path.join("outside")).unwrap(),
                        "locked" => {
                            *lock.borrow_mut() = Some(
                                fs::File::options()
                                    .read(true)
                                    .share_mode(0)
                                    .open(&file)
                                    .unwrap(),
                            )
                        }
                        _ => {
                            let old = path.join("old");
                            fs::rename(&file, &old).unwrap();
                            fs::copy(old, &file).unwrap();
                        }
                    }
                })
                .unwrap();
            drop(lock.borrow_mut().take());
            // PA-I72: each item stands alone. Tracking and a locked file
            // stop the changed folder; a rewritten or hard-linked member of
            // a generated folder does not (the link loses only this name).
            let stops = matches!(change, "tracked" | "locked");
            assert_eq!(
                receipt.items[0].status,
                if stops { "blocked" } else { "deleted" },
                "{change}: {receipt:?}"
            );
            assert_eq!(receipt.items[1].status, "deleted", "{change}: {receipt:?}");
            if stops {
                assert!(file.exists() && receipt.items[0].deleted_bytes == 0);
            } else {
                assert!(!file.exists());
            }
            if change == "hardlink" {
                assert!(path.join("outside").is_file());
            }
        }
    }

    #[test]
    fn permanent_cleanup_receipt_counts_only_finished_outputs_after_a_late_veto() {
        let (_temp, cat, id, path) = fixture(true);
        let plan = cat
            .cleanup_options(vec![id], PreviewMode::Artifacts)
            .unwrap();
        assert!(plan.direct_confirmation);
        let selected = plan.entries.iter().map(|e| e.id.clone()).collect();
        let receipt = cat
            .delete_artifacts(plan.operation_id, selected, true, None, |n, _, _| {
                if n == 2 {
                    fs::write(path.join(".projectarium-keep"), "").unwrap();
                }
            })
            .unwrap();
        let first = &receipt.items[0];
        let second = &receipt.items[1];
        assert!(receipt.permanent);
        assert_eq!(first.status, "deleted", "{receipt:?}");
        assert!(!first.entry.source.exists());
        assert_eq!(first.deleted_bytes, first.entry.bytes);
        assert_eq!(second.status, "blocked");
        assert_eq!((second.deleted_bytes, second.reclaimed_bytes), (0, 0));
        assert!(second.entry.source.exists());
        assert_eq!(fs::read_to_string(path.join("draft.txt")).unwrap(), "work");
        let ledger = fs::read_to_string(receipt.receipt_path).unwrap();
        assert_eq!(ledger.lines().count(), 4);
        assert!(!ledger.contains("destination"));
    }

    #[test]
    fn permanent_review_cannot_reuse_quarantine_approval_or_bypass_late_keep() {
        let (_temp, cat, id, path) = fixture(true);
        for deleting in [false, true] {
            let draft = cat
                .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
                .unwrap();
            let selected = vec![draft.entries[0].id.clone()];
            let r = if deleting {
                cat.review_deletion(draft.operation_id, selected)
            } else {
                cat.review_cleanup(draft.operation_id, selected)
            }
            .unwrap();
            let op = r.plan.operation_id;
            let receipt = cat.delete_artifacts(op, vec![], true, Some(r.phrase), |_, _, _| {
                fs::write(path.join(".projectarium-keep"), "").unwrap();
            });
            if deleting {
                assert_eq!(receipt.unwrap().items[0].status, "blocked");
            } else {
                assert!(receipt.is_err());
            }
            assert!(path.join(".venv").exists() && path.join("node_modules").exists());
        }
    }

    #[test]
    fn direct_confirmation_is_exact_one_use_and_requires_a_clean_draft() {
        let (_temp, cat, id, path) = fixture(false);
        let options = |mode| cat.cleanup_options(vec![id.clone()], mode).unwrap();
        let draft = options(PreviewMode::Artifacts);
        assert!(
            draft.direct_confirmation
                && draft.entries.len() == 2
                && draft.entries.iter().all(|e| e.recommended)
        );
        let chosen = draft
            .entries
            .iter()
            .find(|e| e.source.ends_with("node_modules"))
            .unwrap()
            .id
            .clone();
        let submit = |ids, confirmed| {
            cat.confirm_artifacts(draft.operation_id.clone(), ids, confirmed, |_, _, _| {})
        };
        assert!(submit(vec![], true).is_err());
        assert!(submit(vec![chosen.clone()], false).is_err());
        assert!(submit(vec!["foreign".into()], true).is_err());
        assert!(submit(vec![chosen.clone(), chosen.clone()], true).is_err());
        assert!(path.join("node_modules").exists());
        let receipt = submit(vec![chosen.clone()], true).unwrap();
        assert_eq!(receipt.items.len(), 1);
        assert_eq!(receipt.items[0].status, "quarantined");
        assert!(submit(vec![chosen], true).is_err());
        assert!(path.join(".venv").is_dir());
        let next = options(PreviewMode::Artifacts);
        // A file staged inside the folder after the review still stops it.
        fs::write(path.join(".venv/notes.txt"), "new work").unwrap();
        git(&path, &["add", "-f", ".venv/notes.txt"]);
        assert!(super::stopped(cat.confirm_artifacts(
            next.operation_id,
            vec![next.entries[0].id.clone()],
            true,
            |_, _, _| {}
        )));
        assert!(path.join(".venv/notes.txt").exists());
    }
    #[test]
    fn changed_v2_lock_stops_the_entire_recommended_batch() {
        let (_temp, cat, id, path) = fixture(true);
        fs::remove_file(path.join("node_modules/.package-lock.json")).unwrap();
        let manifest = serde_json::json!({"name":"studio","dependencies":{"demo":"1.0.0"}});
        let demo = serde_json::json!({"version":"1.0.0","integrity":format!("sha512-{}==","A".repeat(86))});
        let lock = serde_json::json!({"name":"studio","requires":true,"lockfileVersion":2,
            "packages":{"":manifest,"node_modules/demo":demo},"dependencies":{"demo":demo}})
        .to_string();
        let file = path.join("package-lock.json");
        fs::write(&file, format!("{lock} ")).unwrap();
        let draft = || {
            cat.cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
                .unwrap()
        };
        let confirm = |plan: CleanupOptions| {
            assert!(
                plan.direct_confirmation && plan.entries.len() == 2,
                "{plan:?}"
            );
            cat.confirm_artifacts(
                plan.operation_id,
                plan.entries.into_iter().map(|e| e.id).collect(),
                true,
                |_, _, _| {},
            )
        };
        let first = draft();
        // node_modules is one folder: a tool writing inside it after the
        // review does not stop the batch (PA-I71).
        fs::write(path.join("node_modules/late.js"), "x").unwrap();
        let result = confirm(first).unwrap();
        assert_eq!(result.items.len(), 2);
        assert!(result.items.iter().all(|item| item.status == "quarantined"));
        assert_eq!(fs::read_to_string(file).unwrap(), format!("{lock} "));
    }

    #[test]
    fn unselected_warnings_allow_direct_cleanup_but_squeaky_never_deletes() {
        let (_temp, cat, id, path) = fixture(true);
        for mode in [PreviewMode::Squeaky, PreviewMode::Artifacts] {
            if mode == PreviewMode::Artifacts {
                // A tracked file in node_modules excludes that folder with
                // a warning; the Python environment is deleted whole.
                fs::write(path.join("node_modules/notes.txt"), "keep").unwrap();
                git(&path, &["add", "-f", "node_modules/notes.txt"]);
            }
            let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
            // PA-8.1: only selectable entries decide how cleanup is confirmed.
            assert_eq!(plan.direct_confirmation, mode == PreviewMode::Artifacts);
            let folder = if mode == PreviewMode::Artifacts {
                ".venv"
            } else {
                "node_modules"
            };
            let entry = plan
                .entries
                .iter()
                .find(|e| e.source.ends_with(folder))
                .unwrap();
            assert!(entry.recommended);
            if mode == PreviewMode::Squeaky {
                assert!(cat
                    .delete_artifacts(
                        plan.operation_id.clone(),
                        vec![entry.id.clone()],
                        true,
                        None,
                        |_, _, _| {}
                    )
                    .is_err());
                assert!(cat
                    .review_deletion(plan.operation_id.clone(), vec![entry.id.clone()])
                    .is_err());
                assert!(cat
                    .confirm_artifacts(
                        plan.operation_id,
                        vec![entry.id.clone()],
                        true,
                        |_, _, _| {}
                    )
                    .is_err());
                assert!(entry.source.exists());
            } else {
                assert!(!plan.warnings.is_empty());
                let receipt = cat
                    .delete_artifacts(
                        plan.operation_id,
                        vec![entry.id.clone()],
                        true,
                        None,
                        |_, _, _| {},
                    )
                    .unwrap();
                assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
                assert!(!entry.source.exists());
                assert!(path.join("node_modules/notes.txt").exists());
            }
        }
    }
    fn review(cat: &Catalog, id: &str) -> CleanupReview {
        let plan = cat
            .cleanup_options(vec![id.to_owned()], PreviewMode::Artifacts)
            .unwrap();
        assert_eq!(plan.entries.len(), 2, "{plan:?}");
        assert!(plan.entries.iter().all(|e| e.directory));
        cat.review_cleanup(
            plan.operation_id,
            plan.entries.into_iter().map(|e| e.id).collect(),
        )
        .unwrap()
    }
    #[test]
    fn history_requires_the_original_object_and_a_complete_consistent_ledger() {
        let (_temp, cat, id, _) = fixture(true);
        let review = review(&cat, &id);
        let receipt = cat
            .apply_cleanup(review.plan.operation_id, review.phrase, |_, _, _| {})
            .unwrap();
        let e = &receipt.items[0].entry;
        let op = &receipt.operation_id;
        assert_eq!(
            cat.cleanup_history().unwrap().moves.len(),
            receipt.items.len()
        );
        assert_eq!(
            cat.cleanup_folder(op, &e.id, &e.object_id).unwrap(),
            e.destination
        );
        assert!(cat.cleanup_folder("../", &e.id, &e.object_id).is_err());
        assert!(cat.cleanup_folder(op, &e.id, "different").is_err());
        fs::rename(&e.destination, e.destination.with_extension("saved")).unwrap();
        fs::create_dir(&e.destination).unwrap();
        assert!(cat.cleanup_folder(op, &e.id, &e.object_id).is_err());
        let text = fs::read_to_string(&receipt.receipt_path).unwrap();
        let mut legacy = text.clone();
        for row in &receipt.items {
            legacy = legacy.replace(&format!(r#""object_id":"{}","#, row.entry.object_id), "");
        }
        assert!(!legacy.contains("object_id"));
        fs::write(&receipt.receipt_path, legacy).unwrap();
        let old = cat.cleanup_history().unwrap();
        assert_eq!(old.moves.len(), receipt.items.len());
        assert!(old.moves.iter().all(|row| !row.available));
        assert!(cat.cleanup_folder(op, &e.id, "").is_err());
        fs::write(
            &receipt.receipt_path,
            text.replace(".quarantined", ".different"),
        )
        .unwrap();
        assert_eq!(cat.cleanup_history().unwrap().incomplete, 1);
        fs::write(&receipt.receipt_path, text.lines().next().unwrap()).unwrap();
        assert!(cat.cleanup_history().unwrap().moves.is_empty());
    }

    #[test]
    fn committed_and_pristine_repos_quarantine_exact_verified_folders() {
        for committed in [true, false] {
            let (_temp, cat, id, path) = fixture(committed);
            let review = review(&cat, &id);
            assert!(cat
                .apply_cleanup(review.plan.operation_id.clone(), "OK".into(), |_, _, _| {})
                .is_err());
            let receipt = cat
                .apply_cleanup(review.plan.operation_id, review.phrase, |_, _, _| {})
                .unwrap();
            for item in &receipt.items {
                assert_eq!(item.status, "quarantined", "{item:?}");
                assert!(item.entry.destination.is_dir());
                assert!(!item.entry.source.exists());
                assert_eq!(item.entry.head.is_empty(), !committed);
                let file = if item.entry.source.ends_with(".venv") {
                    "Scripts/python.exe"
                } else {
                    "demo/index.js"
                };
                assert!(item.entry.destination.join(file).is_file());
            }
            assert_eq!(fs::read(path.join("draft.txt")).unwrap(), b"work");
            if !committed {
                assert!(!path.join(".git/index").exists());
            }
        }
    }
    #[test]
    fn reject_late_file_keep_or_tracking_before_first_move() {
        // PA-I71: a new file or a removed rule no longer stops a recognized
        // folder before the first move; it is part of the whole folder.
        for change in ["keep", "staged", "tracked"] {
            let (_temp, cat, id, path) = fixture(true);
            let approval = review(&cat, &id);
            match change {
                "new" => fs::write(path.join("node_modules/unexpected"), "draft").unwrap(),
                "keep" => fs::write(path.join("node_modules/demo/.projectarium-keep"), "").unwrap(),
                "rule" => fs::write(path.join(".gitignore"), ".venv/\n").unwrap(),
                _ => {
                    git(&path, &["add", "-f", "node_modules/demo/index.js"]);
                    if change == "tracked" {
                        git(&path, &["commit", "-qm", "tracked"]);
                        git(&path, &["rm", "--cached", "node_modules/demo/index.js"]);
                    }
                }
            }
            assert!(super::stopped(cat.apply_cleanup(
                approval.plan.operation_id,
                approval.phrase,
                |_, _, _| {}
            )));
            // PA-I72: the unaffected environment still goes.
            assert!(path.join("node_modules/demo/index.js").is_file());
            let plan = cat
                .cleanup_options(vec![id], PreviewMode::Artifacts)
                .unwrap();
            // A new file or a removed rule is part of the whole folder; a
            // keep marker or a tracked file still excludes it.
            if !matches!(change, "new" | "rule") {
                assert!(plan
                    .entries
                    .iter()
                    .all(|e| !e.source.starts_with(path.join("node_modules"))));
            }
        }
    }
    #[test]
    fn ignored_folders_require_complete_evidence_and_fresh_confirmation() {
        let (_temp, cat, id, path) = fixture(true);
        fs::write(
            path.join(".gitignore"),
            "/generated/\n/mixed/\n/node_modules/\n/.venv/\n",
        )
        .unwrap();
        for name in ["generated", "mixed"] {
            fs::create_dir(path.join(name)).unwrap();
            fs::write(path.join(name).join("build.log"), "log").unwrap();
        }
        fs::write(path.join("mixed/notes.txt"), "personal").unwrap();
        let choose = || {
            let plan = cat
                .cleanup_options(vec![id.clone()], PreviewMode::Squeaky)
                .unwrap();
            // Deep clean (2026-12-19): a folder the project ignores is
            // offered whole, whatever its files are called.
            assert!(plan
                .entries
                .iter()
                .any(|e| e.source == path.join("mixed") && e.directory));
            let selected = plan
                .entries
                .iter()
                .find(|e| e.source == path.join("generated") && e.directory)
                .unwrap_or_else(|| panic!("{plan:?}"));
            cat.review_cleanup(plan.operation_id, vec![selected.id.clone()])
                .unwrap()
        };
        let review = choose();
        fs::write(path.join("generated/build.log"), "new").unwrap();
        assert!(super::stopped(cat.apply_cleanup(
            review.plan.operation_id,
            review.phrase,
            |_, _, _| {}
        )));
        let review = choose();
        let receipt = cat
            .apply_cleanup(review.plan.operation_id, review.phrase, |_, _, _| {})
            .unwrap();
        assert_eq!(receipt.items[0].status, "quarantined");
        assert_eq!(
            fs::read(receipt.items[0].entry.destination.join("build.log")).unwrap(),
            b"new"
        );
        assert_eq!(fs::read(path.join("mixed/notes.txt")).unwrap(), b"personal");
        assert!(path.join("mixed/build.log").is_file());
    }

    #[test]
    fn explorer_rejects_replaced_root() {
        let (_temp, cat, id, path) = fixture(true);
        assert_eq!(cat.root_folder(&id).unwrap(), path);
        fs::rename(&path, path.with_file_name("other")).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(cat.root_folder(&id).is_err());
    }

    #[test]
    fn tracked_navigation_is_bound_to_the_draft_and_directory_identity() {
        let (_temp, cat, id, path) = fixture(true);
        git(&path, &["add", "-f", "node_modules/demo/index.js"]);
        let draft = cat
            .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
            .unwrap();
        let dir = path.join("node_modules").join("demo");
        let open = || cat.tracked_folder(&draft.operation_id, &id);
        assert_eq!(open().unwrap().as_os_str(), dir.as_os_str());
        assert!(cat.tracked_folder("wrong", &id).is_err());
        assert!(cat.tracked_folder(&draft.operation_id, "wrong").is_err());
        fs::rename(&dir, path.join("moved")).unwrap();
        fs::create_dir(&dir).unwrap();
        assert!(open().is_err());
    }

    #[test]
    fn initial_branch_keeps_staged_sources_and_blocks_staged_output() {
        let (_temp, cat, id, path) = fixture(false);
        git(&path, &["add", "draft.txt"]);
        fs::write(path.join("draft.txt"), "newer local edit").unwrap();
        let approved = review(&cat, &id);
        git(&path, &["add", "-f", "node_modules/demo/index.js"]);
        assert!(super::stopped(cat.apply_cleanup(
            approved.plan.operation_id,
            approved.phrase,
            |_, _, _| {}
        )));
        let plan = cat
            .cleanup_options(vec![id], PreviewMode::Artifacts)
            .unwrap();
        // PA-I72: the unaffected environment went in the same run.
        assert!(plan.entries.is_empty(), "{plan:?}");
        assert!(!path.join(".venv").exists());
        assert!(path.join("node_modules/demo/index.js").exists());
        assert_eq!(
            fs::read(path.join("draft.txt")).unwrap(),
            b"newer local edit"
        );
    }

    #[test]
    fn no_history_allows_deep_clean_but_not_corrupt_repos() {
        let (_temp, cat, id, path) = fixture(false);
        let plan = cat
            .cleanup_options(vec![id.clone()], PreviewMode::Squeaky)
            .unwrap();
        assert!(!plan.entries.is_empty(), "{plan:?}");
        fs::create_dir_all(path.join("target/debug")).unwrap();
        fs::write(path.join("target/debug/.cargo-lock"), "").unwrap();
        fs::write(path.join("Cargo.toml"), "[package]\n").unwrap();
        let plan = cat
            .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
            .unwrap();
        assert!(plan
            .entries
            .iter()
            .any(|e| e.directory && e.source.ends_with("target")));
        // A blob left from staging twice is not history (PA-I72).
        git(&path, &["hash-object", "-w", "draft.txt"]);
        for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
            let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
            assert!(!plan.entries.is_empty(), "{mode:?}: {:?}", plan.exclusions);
        }
        // A commit whose branch is gone is history the review cannot see.
        git(&path, &["add", "draft.txt"]);
        git(&path, &["commit", "-qm", "lost"]);
        git(&path, &["update-ref", "-d", "HEAD"]);
        git(&path, &["rm", "-q", "--cached", "draft.txt"]);
        for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
            let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
            assert!(plan.entries.is_empty());
        }
    }
}
