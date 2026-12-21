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
fn saved_list_opens_at_once_and_never_approves_a_member_that_stopped_qualifying() {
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
    let _ = (warm, selected);
    // PA-I72: the dialog shows the saved list at once; measuring in the
    // background brings it up to date.
    let (shown, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
    assert_eq!(modules(&shown).bytes, old);
    cat.warm_cleanup(vec![id.clone()], Squeaky).unwrap();
    let (refreshed, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
    assert_eq!(modules(&refreshed).bytes, old + 2);
    // A saved list never approves a member that stopped qualifying: it is
    // reported on its own. A content rewrite alone is part of the folder.
    git(&app, &["add", "-f", FILE]);
    let selected = vec![modules(&refreshed).id.clone()];
    let receipt = cat
        .confirm_cleanup(refreshed.operation_id, selected, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "blocked", "{receipt:?}");
    assert_eq!(
        fs::read_to_string(app.join(FILE)).unwrap(),
        "export default 123"
    );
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
    let receipt = cat
        .confirm_cleanup(warm.operation_id, selected, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "blocked", "{receipt:?}");
    assert!(app.join(FILE).is_file());
    cat.remeasure_cleanup(vec![id.clone()], Squeaky).unwrap();
    let (changed, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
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
        assert_eq!(hits, 1);
        let _ = &row;
        eprintln!("unchanged restart hits {hits}");
    }
    fs::write(app.join(FILE), "export default 1234").unwrap();
    let cat = Catalog::at(state).unwrap();
    let (_watch, _changes) = watch(&cat, temp.path());
    // PA-I72: the saved list shows first; the next measure recounts.
    let (shown, hits) = review(&cat, &id);
    assert_eq!(hits, 1);
    assert_eq!(modules(&shown).bytes, before);
    cat.warm_cleanup(vec![id.clone()], Squeaky).unwrap();
    let (changed, _) = review(&cat, &id);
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
            git(&app, &["add", "-f", FILE]);
        }
        let receipt = cat
            .confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {})
            .unwrap();
        assert_eq!(receipt.items[0].status == "blocked", changed, "{receipt:?}");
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
    // PA-I72: both saved lists show at once; measuring the edited
    // project brings its list up to date, and only for that scope.
    assert!(batch(Squeaky)
        .0
        .entries
        .iter()
        .all(|e| !e.source.ends_with("local.tmp")));
    cat.warm_cleanup(vec![id.clone()], Squeaky).unwrap();
    let (deep, _, hits) = batch(Squeaky);
    assert_eq!(hits, 2);
    assert!(deep
        .entries
        .iter()
        .any(|e| e.source.ends_with("local.tmp") && e.recycle));
    let (clean, _, hits) = batch(Artifacts);
    assert_eq!(hits, 2);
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
    git(&app, &["add", "-f", FILE]);
    let receipt = cat
        .confirm_cleanup(draft.operation_id, selected, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "blocked", "{receipt:?}");
    assert!(app.join(FILE).is_file());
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

// PA-I58 and PA-I66 · confirmation evidence and receipt estimates.

/// Projects with verified npm output and one ignored scratch file that only
/// Deep clean offers. The catalog root is registered as given.
fn scratch_projects(temp: &Path, root: &Path, names: &[&str]) -> (Catalog, Vec<String>) {
    let ids = names
        .iter()
        .map(|name| {
            let path = root.join(name);
            project(&path);
            fs::write(path.join("notes.tmp"), "scratch notes\n").unwrap();
            identity(&path).unwrap()
        })
        .collect::<Vec<_>>();
    let cat = catalog(temp, root);
    cat.warm_cleanup(ids.clone(), Artifacts).unwrap();
    cat.warm_cleanup(ids.clone(), Squeaky).unwrap();
    for id in &ids {
        cat.output_bytes(id, || false).unwrap();
    }
    (cat, ids)
}

fn potential(cat: &Catalog, id: &str) -> CleanupPotential {
    cat.cleanup_potential()
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
}

/// File names of the entries in a saved review row.
fn saved_row(temp: &Path, id: &str, mode: PreviewMode) -> Vec<String> {
    let db = temp.join("state").join("catalog.sqlite");
    let saved = index::cache_get(&db, id, &format!("cleanup-1-{mode:?}"))
        .unwrap()
        .unwrap();
    let row: serde_json::Value = serde_json::from_str(&saved.value).unwrap();
    let mut names = row["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            Path::new(e["source"].as_str().unwrap())
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn entry<'a>(plan: &'a CleanupOptions, id: &str, name: &str) -> &'a CleanupEntry {
    plan.entries
        .iter()
        .find(|e| e.checkout_id == id && e.source.ends_with(name))
        .unwrap()
}

#[test]
fn receipt_lowers_saved_estimates_once_and_survives_restart() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = temp.path().join("work");
    let (cat, ids) = scratch_projects(temp.path(), &root, &["app"]);
    let id = &ids[0];
    let before = potential(&cat, id);
    let output = before.clean.unwrap();
    assert!(output > 0 && !before.pending);
    assert_eq!(
        saved_row(temp.path(), id, Squeaky),
        ["node_modules", "notes.tmp"]
    );
    assert_eq!(saved_row(temp.path(), id, Artifacts), ["node_modules"]);
    let plan = cat.cleanup_options(vec![id.clone()], Artifacts).unwrap();
    let modules = entry(&plan, id, "node_modules").clone();
    let deep = cat.cleanup_options(vec![id.clone()], Squeaky).unwrap();
    let notes = entry(&deep, id, "notes.tmp").bytes;
    assert_eq!(before.deep, Some(modules.bytes + notes));
    let receipt = cat
        .confirm_cleanup(
            plan.operation_id,
            vec![modules.id.clone()],
            vec![],
            |_, _, _| {},
        )
        .unwrap();
    assert_eq!(receipt.items.len(), 1);
    assert_eq!(receipt.items[0].status, "deleted");
    let check = |cat: &Catalog| {
        let after = potential(cat, id);
        assert_eq!(after.clean, Some(output.saturating_sub(modules.bytes)));
        // The remaining estimate is dated by the receipt, not the old measurement.
        assert!(after.clean_checked >= before.clean_checked);
        // The folder left both scopes once: Deep clean keeps only the file.
        assert_eq!(after.deep, Some(notes));
        assert!(after.pending);
        assert_eq!(saved_row(temp.path(), id, Squeaky), ["notes.tmp"]);
        assert!(saved_row(temp.path(), id, Artifacts).is_empty());
        assert!(cat
            .pending()
            .unwrap()
            .iter()
            .any(|p| p.id == *id && p.reason == "cleanup"));
    };
    check(&cat);
    assert!(!cat.apply_receipt(&receipt).unwrap());
    check(&cat);
    drop(cat);
    let cat = Catalog::at(temp.path().join("state")).unwrap();
    check(&cat);
    assert!(!cat.apply_receipt(&receipt).unwrap());
    check(&cat);
    // An updated row is display only: a new review inspects live evidence.
    let fresh = cat.cleanup_options(vec![id.clone()], Squeaky).unwrap();
    assert_eq!(fresh.entries.len(), 1);
    assert!(fresh.entries[0].source.ends_with("notes.tmp"));
}

#[test]
fn partial_receipt_keeps_failed_and_unchecked_entries() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = temp.path().join("work");
    let (cat, ids) = scratch_projects(temp.path(), &root, &["a", "b"]);
    let (a, b) = (&ids[0], &ids[1]);
    let before_b = potential(&cat, b);
    let output_a = potential(&cat, a).clean.unwrap();
    let plan = cat.cleanup_options(ids.clone(), Squeaky).unwrap();
    let modules = entry(&plan, a, "node_modules").clone();
    let failing = entry(&plan, b, "notes.tmp").id.clone();
    // The Recycle Bin refuses b's scratch file; a's notes stay unchecked.
    cat.simulate_recycle_bin(None);
    let receipt = cat
        .confirm_cleanup(
            plan.operation_id,
            vec![modules.id.clone(), failing.clone()],
            vec![failing],
            |_, _, _| {},
        )
        .unwrap();
    let status = |id: &str| {
        receipt
            .items
            .iter()
            .find(|i| i.entry.checkout_id == id)
            .unwrap()
            .status
            .clone()
    };
    assert_eq!(status(a), "deleted");
    assert_eq!(status(b), "blocked");
    assert!(root.join("b/notes.tmp").is_file());
    let after_a = potential(&cat, a);
    assert_eq!(after_a.clean, Some(output_a.saturating_sub(modules.bytes)));
    assert_eq!(saved_row(temp.path(), a, Squeaky), ["notes.tmp"]);
    let after_b = potential(&cat, b);
    assert_eq!(
        (after_b.clean, after_b.deep),
        (before_b.clean, before_b.deep)
    );
    assert_eq!(
        saved_row(temp.path(), b, Squeaky),
        ["node_modules", "notes.tmp"]
    );
    assert!(after_a.pending && after_b.pending);
}

#[test]
fn absent_and_present_units_settle_by_identity_with_forward_slash_root() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let native = temp.path().join("work");
    fs::create_dir_all(&native).unwrap();
    // Register the root with forward slashes; entries still match by identity.
    let root = std::path::PathBuf::from(native.to_string_lossy().replace('\\', "/"));
    let (cat, ids) = scratch_projects(temp.path(), &root, &["gone", "kept"]);
    let (gone, kept) = (&ids[0], &ids[1]);
    let output = potential(&cat, gone).clean.unwrap();
    let (plan, _, _) = cat
        .cleanup_inventory(ids.clone(), Squeaky, |_, _, _| {})
        .unwrap();
    let absent = entry(&plan, gone, "node_modules").clone();
    let present = entry(&plan, kept, "node_modules").id.clone();
    fs::rename(native.join("gone/node_modules"), temp.path().join("moved")).unwrap();
    let receipt = cat
        .confirm_cleanup(
            plan.operation_id,
            vec![absent.id.clone(), present],
            vec![],
            |_, _, _| {},
        )
        .unwrap();
    let mut statuses = receipt
        .items
        .iter()
        .map(|i| i.status.as_str())
        .collect::<Vec<_>>();
    statuses.sort();
    assert_eq!(statuses, ["already_absent", "deleted"]);
    assert!(!native.join("kept/node_modules").exists());
    assert!(native.join("kept/package.json").is_file());
    assert!(temp.path().join("moved/demo/index.js").is_file());
    let after = potential(&cat, gone);
    assert_eq!(after.clean, Some(output.saturating_sub(absent.bytes)));
    for id in [gone, kept] {
        assert_eq!(saved_row(temp.path(), id, Squeaky), ["notes.tmp"]);
        assert!(saved_row(temp.path(), id, Artifacts).is_empty());
        assert!(potential(&cat, id).pending);
    }
}

#[test]
fn each_item_boundary_rechecks_after_the_preflight() {
    for mode in [Artifacts, Squeaky] {
        for staged in [false, true] {
            let temp = tempfile::tempdir_in(fixture_base()).unwrap();
            let root = temp.path().join("work");
            let (cat, ids) = scratch_projects(temp.path(), &root, &["a", "b"]);
            let plan = cat.cleanup_options(ids.clone(), mode).unwrap();
            let selected = ids
                .iter()
                .map(|id| entry(&plan, id, "node_modules").id.clone())
                .collect::<Vec<_>>();
            let touched = std::cell::RefCell::new(None);
            // After the preflight passed, change the project processed second:
            // stage a dependency file, or rewrite it with the same size.
            let receipt = cat
                .confirm_cleanup(plan.operation_id, selected, vec![], |n, _, current| {
                    if n != 1 {
                        return;
                    }
                    let other = ids.iter().find(|id| *id != current).unwrap();
                    let path = root.join(if *other == ids[0] { "a" } else { "b" });
                    if staged {
                        git(&path, &["add", "-f", FILE]);
                    } else {
                        fs::write(path.join(FILE), "export default 2").unwrap();
                    }
                    *touched.borrow_mut() = Some((other.clone(), path));
                })
                .unwrap();
            let (other, path) = touched.into_inner().unwrap();
            for item in &receipt.items {
                // PA-I72: a generated folder rewritten by its tool still
                // goes; a file in it that Git now tracks stops that item.
                let expected = if item.entry.checkout_id == other && staged {
                    "blocked"
                } else {
                    "deleted"
                };
                assert_eq!(item.status, expected, "{mode:?} {staged} {item:?}");
            }
            if staged {
                assert_eq!(
                    fs::read_to_string(path.join(FILE)).unwrap(),
                    "export default 1"
                );
                // Its saved estimates stay until the pending pass measures again.
                assert_eq!(
                    saved_row(temp.path(), &other, Squeaky),
                    ["node_modules", "notes.tmp"]
                );
                assert!(potential(&cat, &other).pending);
            } else {
                assert!(!path.join(FILE).exists());
            }
        }
    }
}
