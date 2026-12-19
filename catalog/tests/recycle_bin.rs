#![cfg(windows)]
//! Exercises the real Windows Recycle Bin once. Ignored by default because it
//! leaves one small synthetic file in the user's Recycle Bin. Run with
//! `cargo test -p catalog --test recycle_bin -- --ignored`.
use catalog::Catalog;
use model::PreviewMode;
use std::{fs, path::Path, process::Command};

fn git(dir: &Path, args: &[&str]) {
    assert!(Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success());
}

#[test]
#[ignore = "touches the real Recycle Bin"]
fn deep_clean_sends_an_ignored_file_to_the_real_recycle_bin() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("recycle-check");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join(".gitignore"), "*.tmp\n").unwrap();
    fs::write(path.join("projectarium-recycle-check.tmp"), "synthetic").unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    let cat = Catalog::at(temp.path().join("state")).unwrap();
    cat.add(root, false, true).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    let id = model::identity(&path).unwrap();
    let plan = cat.cleanup_options(vec![id], PreviewMode::Squeaky).unwrap();
    let all: Vec<String> = plan.entries.iter().map(|e| e.id.clone()).collect();
    assert_eq!(all.len(), 1, "{plan:?}");
    let receipt = cat
        .confirm_cleanup(plan.operation_id, all.clone(), all, |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "recycled", "{receipt:?}");
    assert!(!path.join("projectarium-recycle-check.tmp").exists());
}
