#![cfg(windows)]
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

/// A committed project with verified npm output and a Python environment.
fn project(path: &Path, venv: bool) {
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
    if venv {
        fs::create_dir_all(path.join(".venv/Scripts")).unwrap();
        fs::create_dir_all(path.join(".venv/Lib/site-packages")).unwrap();
        fs::write(
            path.join(".venv/pyvenv.cfg"),
            "home = C:\\Python312\ninclude-system-site-packages = false\nversion = 3.12.1\n",
        )
        .unwrap();
        fs::write(path.join(".venv/Scripts/python.exe"), b"MZfixture").unwrap();
    }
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

fn ids(plan: &CleanupOptions, pick: impl Fn(&CleanupEntry) -> bool) -> Vec<String> {
    plan.entries
        .iter()
        .filter(|e| pick(e))
        .map(|e| e.id.clone())
        .collect()
}

fn fixture(temp: &Path) -> (Catalog, std::path::PathBuf, String) {
    let root = temp.join("work");
    let app = root.join("app");
    project(&app, true);
    let id = identity(&app).unwrap();
    (catalog(temp, &root), app, id)
}

fn assert_absent(receipt: &ActionReceipt) {
    let entries: Vec<_> = receipt
        .items
        .iter()
        .filter(|i| i.status == "already_absent")
        .collect();
    assert_eq!(entries.len(), 1, "{receipt:?}");
    let item = entries[0];
    assert_eq!((item.deleted_bytes, item.reclaimed_bytes), (0, 0));
    assert!(item.entry.source.ends_with("node_modules"));
    assert!(item.entry.destination.as_os_str().is_empty());
}

#[test]
fn already_absent_only_requires_valid_confirmation_and_is_one_shot() {
    for expired in [false, true] {
        let tmp = tempfile::tempdir_in(fixture_base()).unwrap();
        let (cat, app, id) = fixture(tmp.path());
        let (plan, _, _) = cat
            .cleanup_inventory(vec![id], PreviewMode::Squeaky, |_, _, _| {})
            .unwrap();
        let selected = ids(&plan, |e| e.source.ends_with("node_modules"));
        assert_eq!(selected.len(), 1);
        fs::rename(app.join("node_modules"), tmp.path().join("removed")).unwrap();
        if expired {
            cat.expire_cleanup_review();
        }
        let confirm = |items, risky| {
            cat.confirm_cleanup(plan.operation_id.clone(), items, risky, |_, _, _| {})
        };
        assert!(confirm([selected.clone(), selected.clone()].concat(), vec![]).is_err());
        assert!(confirm(selected.clone(), selected.clone()).is_err());
        let receipt = confirm(selected.clone(), vec![]).unwrap();
        assert_absent(&receipt);
        assert_eq!(receipt.items.len(), 1);
        assert!(receipt.receipt_path.is_file());
        assert!(confirm(selected, vec![]).is_err());
        assert!(app.join(".venv").exists());
    }
}

#[test]
fn mixed_absence_rechecks_remaining_selection() {
    for changed in [false, true] {
        let tmp = tempfile::tempdir_in(fixture_base()).unwrap();
        let (cat, app, id) = fixture(tmp.path());
        let plan = cat
            .cleanup_options(vec![id], PreviewMode::Artifacts)
            .unwrap();
        let selected = ids(&plan, |e| e.directory && e.recommended);
        assert_eq!(selected.len(), 2, "{plan:?}");
        fs::rename(app.join("node_modules"), tmp.path().join("removed")).unwrap();
        if changed {
            fs::write(app.join(".venv/.projectarium-keep"), "keep").unwrap();
        }
        let result = cat.confirm_cleanup(plan.operation_id, selected.clone(), vec![], |_, _, _| {});
        if changed {
            // PA-I72: the kept folder stops only itself.
            let receipt = result.unwrap();
            assert_absent(&receipt);
            let venv = receipt
                .items
                .iter()
                .find(|i| i.entry.source.ends_with(".venv"))
                .unwrap();
            assert_eq!(venv.status, "blocked", "{receipt:?}");
            assert!(app.join(".venv/.projectarium-keep").exists());
        } else {
            let receipt = result.unwrap();
            assert!(selected
                .iter()
                .all(|id| receipt.items.iter().any(|item| item.entry.id == *id)));
            assert_absent(&receipt);
            assert_eq!(receipt.items.len(), 2);
            assert!(receipt.items.iter().any(|e| e.status == "deleted"));
            assert!(!app.join(".venv").exists());
        }
        assert!(app.join("package.json").exists());
    }
}

#[test]
fn checkout_replacement_and_dangling_junction_are_never_absence() {
    for junction in [false, true] {
        let tmp = tempfile::tempdir_in(fixture_base()).unwrap();
        let (cat, app, id) = fixture(tmp.path());
        let plan = cat
            .cleanup_options(vec![id], PreviewMode::Artifacts)
            .unwrap();
        let selected = ids(&plan, |e| e.source.ends_with("node_modules"));
        assert_eq!(selected.len(), 1);
        let removed = tmp.path().join("removed");
        if junction {
            fs::rename(app.join("node_modules"), &removed).unwrap();
            let status = Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(app.join("node_modules"))
                .arg(&removed)
                .output()
                .unwrap();
            assert!(status.status.success());
            fs::rename(&removed, tmp.path().join("moved")).unwrap();
        } else {
            fs::rename(&app, &removed).unwrap();
            fs::create_dir(&app).unwrap();
        }
        // Neither counts as already gone, and nothing is deleted (PA-I72:
        // reported on its own, or the whole run refused).
        match cat.confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {}) {
            Err(_) => {}
            Ok(r) => assert!(
                r.items
                    .iter()
                    .all(|i| i.status == "blocked" && i.deleted_bytes == 0),
                "{r:?}"
            ),
        }
        let kept = if junction { "moved" } else { "removed" };
        assert!(
            tmp.path().join(kept).join("node_modules").exists()
                || tmp.path().join(kept).join("demo").exists()
                || fs::read_dir(tmp.path().join(kept))
                    .unwrap()
                    .next()
                    .is_some()
        );
    }
}
#[test]
fn restarted_inventory_accepts_absence_after_review() {
    use std::{
        sync::{mpsc, Arc},
        time::Duration,
    };
    let tmp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(tmp.path());
    let probe = tmp.path().join("work/probe");
    project(&probe, false);
    cat.scan(None, true, &|_| {}).unwrap();
    cat.warm_cleanup(vec![id.clone()], PreviewMode::Squeaky)
        .unwrap();
    drop(cat);
    let cat = Catalog::at(tmp.path().join("state")).unwrap();
    cat.simulate_recycle_bin(None);
    let (tx, rx) = mpsc::channel();
    let _watch = cat
        .watch_with(
            Arc::new(|_| {}),
            Arc::new(move |ids| {
                let _ = tx.send(ids);
            }),
        )
        .unwrap();
    let probe_id = identity(&probe).unwrap();
    assert!((0..12).any(|i| {
        fs::write(probe.join("heartbeat.tmp"), [i]).unwrap();
        rx.recv_timeout(Duration::from_secs(1))
            .is_ok_and(|ids| ids.contains(&probe_id))
    }));
    let (plan, _, hits) = cat
        .cleanup_inventory(vec![id], PreviewMode::Squeaky, |_, _, _| {})
        .unwrap();
    eprintln!("journal restart hits {hits}");
    let selected = ids(&plan, |e| e.source.ends_with("node_modules"));
    assert_eq!(selected.len(), 1);
    fs::rename(app.join("node_modules"), tmp.path().join("removed")).unwrap();
    assert_absent(
        &cat.confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {})
            .unwrap(),
    );
}

#[test]
fn an_accepted_file_already_gone_is_done() {
    let tmp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = fixture(tmp.path());
    fs::write(app.join("extra.tmp"), b"data").unwrap();
    let plan = cat.cleanup_options(vec![id], PreviewMode::Squeaky).unwrap();
    let selected = ids(&plan, |e| e.source.ends_with("extra.tmp"));
    assert_eq!(selected.len(), 1, "{plan:?}");
    fs::rename(app.join("extra.tmp"), tmp.path().join("removed")).unwrap();
    // PA-I72: an accepted file that is already gone is simply done.
    let receipt = cat
        .confirm_cleanup(plan.operation_id, selected.clone(), selected, |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items.len(), 1);
    assert_eq!(receipt.items[0].status, "already_absent");
    assert!(tmp.path().join("removed").is_file());
}
