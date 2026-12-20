#![cfg(windows)]
use catalog::{Catalog, Watcher};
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

/// A committed project with verified npm output.
fn project(path: &Path) {
    fs::create_dir_all(path.join("node_modules/demo")).unwrap();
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
        "/node_modules/\n/.venv/\n/target/\n*.tmp\n",
    )
    .unwrap();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["add", "package.json", ".gitignore"]);
    git(path, &["commit", "-qm", "baseline"]);
}

fn catalog(temp: &Path, root: &Path) -> Catalog {
    let cat = Catalog::at(temp.join("state")).unwrap();
    // Never touch the real Recycle Bin from tests.
    let bin = temp.join("recycle-bin");
    fs::create_dir_all(&bin).unwrap();
    cat.simulate_recycle_bin(Some(bin));
    cat.add(root.to_owned(), false, true).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    cat
}
use model::PreviewMode::{Artifacts, Squeaky};
use std::{
    sync::{mpsc, Arc},
    time::Duration,
};
const FILE: &str = "node_modules/demo/index.js";

fn fixture(temp: &Path) -> (Catalog, std::path::PathBuf, String) {
    let root = temp.join("work");
    let app = root.join("app");
    project(&app);
    project(&root.join("probe"));
    let id = identity(&app).unwrap();
    (catalog(temp, &root), app, id)
}

// Wait for a real callback from a sibling. Do not mutate the subject of a
// restart test just to discover when the worker has attached its watches.
fn watch(cat: &Catalog, temp: &Path) -> (Watcher, mpsc::Receiver<Vec<String>>) {
    let (tx, rx) = mpsc::channel();
    let watcher = cat
        .watch_with(
            Arc::new(|_| {}),
            Arc::new(move |ids| {
                let _ = tx.send(ids);
            }),
        )
        .unwrap();
    let probe = temp.join("work/probe");
    let id = identity(&probe).unwrap();
    for i in 0..12 {
        fs::write(probe.join("heartbeat.tmp"), [i]).unwrap();
        if rx
            .recv_timeout(Duration::from_secs(1))
            .is_ok_and(|ids| ids.contains(&id))
        {
            return (watcher, rx);
        }
    }
    panic!("no watcher callback for probe");
}
fn review(cat: &Catalog, id: &str) -> (CleanupOptions, usize) {
    let (options, snapshot, hits) = cat
        .cleanup_inventory(vec![id.into(), id.into()], Squeaky, |_, total, _| {
            assert_eq!(total, 1)
        })
        .unwrap();
    assert_eq!(snapshot.projects.len(), 1);
    (options, hits)
}
fn modules(options: &CleanupOptions) -> &CleanupEntry {
    assert_eq!(options.entries.len(), 1, "{options:?}");
    let e = &options.entries[0];
    assert!(e.source.ends_with("node_modules") && e.directory && e.recommended);
    e
}

#[test]
fn watched_review_reuses_until_nested_write_and_rejects_stale_confirmation() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    let (_watch, changes) = watch(&cat, temp.path());
    let (cold, hits) = review(&cat, &id);
    assert_eq!(hits, 0);
    let (warm, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
    assert_ne!(cold.operation_id, warm.operation_id);
    assert_ne!(modules(&cold).id, modules(&warm).id);
    let old = modules(&warm).bytes;
    let selected = vec![modules(&warm).id.clone()];
    fs::write(app.join(FILE), "export default 123").unwrap();
    assert!(changes
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .contains(&id));
    assert!(cat
        .confirm_cleanup(warm.operation_id, selected, vec![], |_, _, _| {})
        .is_err());
    assert_eq!(
        fs::read_to_string(app.join(FILE)).unwrap(),
        "export default 123"
    );
    let (changed, hits) = review(&cat, &id);
    assert_eq!(hits, 0);
    assert_eq!(modules(&changed).bytes, old + 2);
    let (refreshed, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
    assert_eq!(modules(&refreshed).bytes, old + 2);
}

#[test]
fn newly_staged_dependency_stays_protected() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    let (_watch, changes) = watch(&cat, temp.path());
    cat.warm_cleanup(vec![id.clone()], Squeaky).unwrap();
    let (warm, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
    let selected = vec![modules(&warm).id.clone()];
    git(&app, &["add", "-f", FILE]);
    assert!(changes
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .contains(&id));
    assert!(cat
        .confirm_cleanup(warm.operation_id, selected, vec![], |_, _, _| {})
        .is_err());
    assert!(app.join(FILE).is_file());
    let (changed, hits) = review(&cat, &id);
    assert_eq!(hits, 0);
    assert!(changed
        .entries
        .iter()
        .all(|e| !e.source.starts_with(app.join("node_modules"))));
}

#[test]
fn warming_another_mode_preserves_the_active_review() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    let (_watch, _changes) = watch(&cat, temp.path());
    cat.warm_cleanup(vec![id.clone()], Squeaky).unwrap();
    let (warm, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
    let selected = vec![modules(&warm).id.clone()];
    cat.warm_cleanup(vec![id], Artifacts).unwrap();
    cat.confirm_cleanup(warm.operation_id, selected, vec![], |_, _, _| {})
        .unwrap();
    assert!(!app.join("node_modules").exists());
    assert!(app.join("package.json").is_file());
}

#[test]
fn restart_requires_journal_continuity_and_recounts_offline_edits() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    let (cold, hits) = review(&cat, &id);
    assert_eq!(hits, 0);
    let before = modules(&cold).bytes;
    drop(cat);
    let state = temp.path().join("state");
    let saved = index::cache_get(&state.join("catalog.sqlite"), &id, "cleanup-1-Squeaky")
        .unwrap()
        .unwrap();
    let row: serde_json::Value = serde_json::from_str(&saved.value).unwrap();
    assert!(!saved.value.contains(&cold.operation_id));
    assert!(!saved.value.contains(&modules(&cold).id));
    {
        let cat = Catalog::at(state.clone()).unwrap();
        let (_watch, _changes) = watch(&cat, temp.path());
        let (unchanged, hits) = review(&cat, &id);
        assert_eq!(modules(&unchanged).bytes, before);
        assert_eq!(hits, usize::from(row["cursor"].is_string()));
        eprintln!("unchanged restart hits {hits}");
    }
    fs::write(app.join(FILE), "export default 1234").unwrap();
    let cat = Catalog::at(state).unwrap();
    let (_watch, _changes) = watch(&cat, temp.path());
    let (changed, hits) = review(&cat, &id);
    assert_eq!(hits, 0);
    assert_eq!(modules(&changed).bytes, before + 3);
}

#[test]
#[ignore = "40,000-file Windows timing fixture"]
fn inventory_speed() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    for n in 0..400 {
        let pkg = app.join(format!("node_modules/pkg{n}"));
        fs::create_dir(&pkg).unwrap();
        for file in 0..100 {
            fs::write(pkg.join(format!("{file}.js")), b"test").unwrap();
        }
    }
    let measure = |cat: &Catalog, label: &str| {
        let start = std::time::Instant::now();
        let (plan, hits) = review(cat, &id);
        let bytes = modules(&plan).bytes;
        eprintln!("{label}: {:?}, {hits} hits, {bytes} bytes", start.elapsed());
        (hits, bytes)
    };
    let (watcher, events) = watch(&cat, temp.path());
    let (hits, bytes) = measure(&cat, "cold");
    assert_eq!(hits, 0);
    assert_eq!(measure(&cat, "warm"), (1, bytes));
    fs::write(app.join("app.ts"), "source").unwrap();
    assert!(events
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .contains(&id));
    assert_eq!(measure(&cat, "source edit"), (0, bytes));
    fs::write(app.join(FILE), "export default 123").unwrap();
    assert!(events
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .contains(&id));
    assert_eq!(measure(&cat, "nested edit"), (0, bytes + 2));
    drop(watcher);
    drop(cat);
    let cat = Catalog::at(temp.path().join("state")).unwrap();
    let (_watcher, _events) = watch(&cat, temp.path());
    assert_eq!(measure(&cat, "restart").1, bytes + 2);
}

#[test]
fn reopened_inventory_requires_live_evidence_even_without_notification() {
    for changed in [true, false] {
        let temp = tempfile::tempdir_in(fixture_base()).unwrap();
        let (cat, app, id) = fixture(temp.path());
        review(&cat, &id);
        drop(cat);
        let cat = Catalog::at(temp.path().join("state")).unwrap();
        let (_watch, _events) = watch(&cat, temp.path());
        let (plan, hits) = review(&cat, &id);
        let selected = vec![modules(&plan).id.clone()];
        if hits == 1 {
            // Disk rows cannot be used directly for the separate deletion action.
            assert!(cat
                .delete_artifacts(
                    plan.operation_id.clone(),
                    selected.clone(),
                    true,
                    None,
                    |_, _, _| {}
                )
                .is_err());
        }
        if changed {
            fs::write(app.join(FILE), "changed before apply").unwrap();
        }
        let result = cat.confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {});
        assert_eq!(result.is_err(), changed, "{result:?}");
        assert_eq!(app.join(FILE).exists(), changed);
        assert!(app.join("package.json").is_file());
    }
}

#[test]
fn batch_refreshes_only_the_edited_project_and_keeps_modes_separate() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    let (_watch, events) = watch(&cat, temp.path());
    let ids = vec![
        id.clone(),
        identity(&temp.path().join("work/probe")).unwrap(),
    ];
    let batch = |mode| {
        cat.cleanup_inventory(ids.clone(), mode, |_, _, _| {})
            .unwrap()
    };
    assert_eq!(batch(Artifacts).2, 0);
    assert_eq!(batch(Squeaky).2, 0);
    assert_eq!(batch(Squeaky).2, 2);
    fs::write(app.join("local.tmp"), "ignored").unwrap();
    assert!(events
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .contains(&id));
    let (deep, _, hits) = batch(Squeaky);
    assert_eq!(hits, 1);
    assert!(deep
        .entries
        .iter()
        .any(|e| e.source.ends_with("local.tmp") && e.recycle));
    let (clean, _, hits) = batch(Artifacts);
    assert_eq!(hits, 1);
    assert!(clean
        .entries
        .iter()
        .all(|e| !e.source.ends_with("local.tmp")));
}

#[test]
#[ignore = "35 real Git checkouts on Windows"]
fn batch_inventory_speed() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = temp.path().join("work");
    project(&root.join("probe"));
    let ids = (0..35)
        .map(|n| {
            let path = root.join(format!("app{n}"));
            project(&path);
            identity(&path).unwrap()
        })
        .collect::<Vec<_>>();
    let cat = catalog(temp.path(), &root);
    let (_watch, events) = watch(&cat, temp.path());
    let measure = |name: &str, expected: usize| {
        let start = std::time::Instant::now();
        let (plan, _, hits) = cat
            .cleanup_inventory(ids.clone(), Squeaky, |_, _, _| {})
            .unwrap();
        eprintln!("{name}: {:?}, {hits} hits", start.elapsed());
        assert_eq!(plan.entries.len(), ids.len());
        assert_eq!(hits, expected);
    };
    measure("cold batch", 0);
    measure("warm batch", 35);
    fs::write(root.join("app0").join(FILE), "export default 123").unwrap();
    assert!(events
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .contains(&ids[0]));
    measure("one dependency changed", 34);
    let m = cat.analysis_metrics().unwrap();
    eprintln!(
        "Git calls including setup {} / {} ms",
        m.git_calls, m.git_ms
    );
    for (k, v) in m.kinds {
        if k.starts_with("cleanup.") {
            eprintln!(
                "{k} count {} reuse {} total {}ms slowest {}ms",
                v.measured, v.reused, v.measured_ms, v.slowest_ms
            );
        }
    }
}

#[test]
fn restart_with_tracked_blocker_preserves_navigation() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    git(&app, &["add", "-f", FILE]);
    fs::write(app.join("Cargo.toml"), "[workspace]").unwrap();
    fs::create_dir_all(app.join("target/debug")).unwrap();
    fs::write(app.join("target/debug/.cargo-lock"), "").unwrap();
    let check = |cat: &Catalog| {
        let (draft, _, _) = cat
            .cleanup_inventory(vec![id.clone()], Artifacts, |_, _, _| {})
            .unwrap();
        assert!(draft.entries.iter().any(|e| e.source.ends_with("target")));
        assert_eq!(
            cat.tracked_folder(&draft.operation_id, &id).unwrap(),
            app.join("node_modules/demo")
        );
    };
    check(&cat);
    drop(cat);
    let cat = Catalog::at(temp.path().join("state")).unwrap();
    let (_watch, _events) = watch(&cat, temp.path());
    check(&cat);
    check(&cat);
}

#[test]
fn month_old_clean_estimate_can_reopen_but_never_approves_changed_members() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(temp.path());
    cat.warm_cleanup(vec![id.clone()], Artifacts).unwrap();
    drop(cat);
    let state = temp.path().join("state");
    let db = state.join("catalog.sqlite");
    let kind = "cleanup-1-Artifacts";
    let mut saved = index::cache_get(&db, &id, kind).unwrap().unwrap();
    let mut row: serde_json::Value = serde_json::from_str(&saved.value).unwrap();
    assert!(row["cursor"].is_null());
    saved.measured -= 31 * 86400;
    row["checked"] = saved.measured.into();
    saved.value = row.to_string();
    index::cache_put(&db, &id, kind, &saved).unwrap();
    let cat = Catalog::at(state).unwrap();
    let (_watch, _events) = watch(&cat, temp.path());
    let (draft, snapshot, hits) = cat
        .cleanup_inventory(vec![id], Artifacts, |_, _, _| {})
        .unwrap();
    assert_eq!(hits, 1);
    assert_eq!(snapshot.checked, saved.measured);
    let selected = vec![modules(&draft).id.clone()];
    fs::write(app.join(FILE), "drift").unwrap();
    assert!(cat
        .confirm_cleanup(draft.operation_id, selected, vec![], |_, _, _| {})
        .is_err());
    assert_eq!(fs::read_to_string(app.join(FILE)).unwrap(), "drift");
}

#[test]
#[ignore = "time confirmation separately on four disposable Git projects"]
fn confirmation_speed() {
    for mode in [Artifacts, Squeaky] {
        let temp = tempfile::tempdir_in(fixture_base()).unwrap();
        let root = temp.path().join("work");
        let ids = (0..4)
            .map(|n| {
                let path = root.join(format!("app{n}"));
                project(&path);
                identity(&path).unwrap()
            })
            .collect();
        let cat = catalog(temp.path(), &root);
        let plan = cat.cleanup_options(ids, mode).unwrap();
        assert_eq!(plan.entries.len(), 4);
        let selected = plan.entries.iter().map(|e| e.id.clone()).collect();
        let before = cat.analysis_metrics().unwrap();
        let start = std::time::Instant::now();
        let receipt = cat
            .confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {})
            .unwrap();
        let elapsed = start.elapsed();
        let after = cat.analysis_metrics().unwrap();
        assert_eq!(receipt.items.len(), 4);
        assert!(receipt.items.iter().all(|r| r.status == "deleted"));
        for n in 0..4 {
            let path = root.join(format!("app{n}"));
            assert!(!path.join("node_modules").exists());
            assert!(path.join("package.json").is_file());
        }
        eprintln!(
            "{mode:?} confirmation {elapsed:?}, Git calls {} / {} ms",
            after.git_calls - before.git_calls,
            after.git_ms - before.git_ms
        );
        for (kind, stage) in after.kinds {
            let previous = before.kinds.get(&kind).map_or(0, |m| m.measured_ms);
            if stage.measured_ms > previous {
                eprintln!("{kind} {} ms", stage.measured_ms - previous);
            }
        }
    }
}
