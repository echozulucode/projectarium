//! Independent Git clones and all archive/quarantine state live under a
//! disposable test directory. The only permitted Git transport is local file.
#![cfg(windows)]

use catalog::Catalog;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn git(dir: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            cmd.env_remove(key);
        }
    }
    let output = cmd
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "NUL")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "Fixture Git {} failed", args[0]);
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

// Compare every relative path and file digest including .git and ignored data.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<[u8; 32]>> {
    let mut pending = vec![root.to_owned()];
    let mut hashes = BTreeMap::new();
    while let Some(parent) = pending.pop() {
        for entry in fs::read_dir(parent).unwrap() {
            let path = entry.unwrap().path();
            let meta = path.symlink_metadata().unwrap();
            assert!(!model::linked(&meta));
            let hash = if meta.is_dir() {
                pending.push(path.clone());
                None
            } else {
                assert!(meta.is_file());
                Some(Sha256::digest(fs::read(&path).unwrap()).into())
            };
            hashes.insert(path.strip_prefix(root).unwrap().to_owned(), hash);
        }
    }
    hashes
}

struct Fixture {
    cat: Catalog,
    source: PathBuf,
    keeper: PathBuf,
    home: PathBuf,
    id: String,
    other: String,
    _temp: tempfile::TempDir,
}
impl Fixture {
    fn shared_origin() -> Self {
        let f = Self::new();
        for path in [&f.source, &f.keeper] {
            git(
                path,
                &[
                    "config",
                    "remote.origin.url",
                    "https://example.invalid/sample/copies.git",
                ],
            );
        }
        f
    }
    fn new() -> Self {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let base = model::plain_path(temp.path()).unwrap();
        let home = base.join("state");
        let root = base.join("Library café");
        let source = root.join("copy1");
        let keeper = root.join("copy2");
        let seed = base.join("seed");
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(seed.join("src")).unwrap();
        git(&seed, &["init", "-q", "-b", "main"]);
        fs::write(seed.join("src/example.txt"), b"local fixture\n").unwrap();
        fs::write(seed.join(".gitignore"), b"*.ignored\n.projectarium-keep\n").unwrap();
        git(&seed, &["add", "--", "src/example.txt", ".gitignore"]);
        git(&seed, &["commit", "-qm", "fixture"]);
        git(
            &base,
            &[
                "clone",
                "--bare",
                "--no-hardlinks",
                "-q",
                "seed",
                "origin.git",
            ],
        );
        for copy in [&source, &keeper] {
            git(
                &base,
                &[
                    "clone",
                    "--no-hardlinks",
                    "-q",
                    "-c",
                    "core.autocrlf=false",
                    "origin.git",
                    copy.to_str().unwrap(),
                ],
            );
        }
        let cat = Catalog::at(home.clone()).unwrap();
        cat.add(root, false, false).unwrap();
        cat.scan(None, false, &|_| {}).unwrap();
        let rows = cat.search(model::Query::default()).unwrap();
        assert_eq!(rows.len(), 2);
        let id = model::identity(&source).unwrap();
        let other = model::identity(&keeper).unwrap();
        assert_ne!(id, other);
        assert!(rows
            .iter()
            .all(|row| row.candidate.id == id || row.candidate.id == other));
        Self {
            cat,
            source,
            keeper,
            home,
            id,
            other,
            _temp: temp,
        }
    }
    fn backup(&self) -> PathBuf {
        let draft = self.cat.archive_plan(&self.id, &|_| {}).unwrap();
        let receipt = self.cat.archive_apply(&draft.id, vec![], &|_| {}).unwrap();
        assert!(receipt.excluded.is_empty());
        receipt.destination
    }
}

#[test]
fn keeper_selection_is_private_persistent_and_compare_and_set() {
    let f = Fixture::shared_origin();
    let root = f.source.parent().unwrap();
    let before = snapshot(root);
    let group = f.cat.observe(&f.id, 6).unwrap().git.origin.unwrap();
    assert!(f.cat.keepers().unwrap().is_empty());
    assert!(f.cat.set_keeper(&f.id, &f.id, None).is_err());
    f.cat.set_keeper(&f.id, &f.other, None).unwrap();
    let reopened = Catalog::at(f.home.clone()).unwrap();
    assert_eq!(
        reopened.keepers().unwrap(),
        BTreeMap::from([(group.clone(), f.id.clone())])
    );
    assert!(reopened.set_keeper(&f.other, &f.id, None).is_err());
    assert!(reopened.clear_keeper(&f.other).is_err());
    reopened
        .set_keeper(&f.other, &f.id, Some(f.id.clone()))
        .unwrap();
    assert_eq!(f.cat.keepers().unwrap()[&group], f.other);
    assert!(f.cat.clear_keeper(&f.id).is_err());
    let stored = fs::read_to_string(f.home.join("Keepers/keepers.json")).unwrap();
    assert!(!stored.contains("example.invalid") && !stored.contains("copy2"));
    assert_eq!(snapshot(root), before);
    fs::rename(&f.source, root.join("moved")).unwrap();
    assert!(f
        .cat
        .set_keeper(&f.id, &f.other, Some(f.other.clone()))
        .is_err());
    f.cat.clear_keeper(&f.other).unwrap();
    assert!(reopened.keepers().unwrap().is_empty());
}

#[test]
fn keeper_change_vetoes_pending_move_across_clients() {
    let f = Fixture::shared_origin();
    f.backup();
    let before = snapshot(f.source.parent().unwrap());
    let draft = f.cat.removal_review(&f.id, &f.other).unwrap();
    let client = Catalog::at(f.home.clone()).unwrap();
    client.set_keeper(&f.id, &f.other, None).unwrap();
    let reason = f.cat.removal_apply(&draft.id, &draft.phrase).unwrap_err();
    assert!(reason.contains("keeper"), "{reason}");
    assert!(f
        .cat
        .removal_review(&f.id, &f.other)
        .unwrap_err()
        .contains("keeper"));
    assert!(!draft.destination.exists());
    client
        .set_keeper(&f.other, &f.id, Some(f.id.clone()))
        .unwrap();
    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    client.clear_keeper(&f.other).unwrap();
    assert!(f.cat.removal_apply(&plan.id, &plan.phrase).is_err());
    assert_eq!(snapshot(f.source.parent().unwrap()), before);
}

#[test]
fn keeper_must_match_live_origin_and_conflicting_survivor_is_blocked() {
    let f = Fixture::new();
    assert!(f.cat.set_keeper(&f.id, &f.other, None).is_err());
    let third = f.source.with_file_name("copy3");
    git(
        f.home.parent().unwrap(),
        &[
            "clone",
            "--no-hardlinks",
            "-q",
            "origin.git",
            third.to_str().unwrap(),
        ],
    );
    f.cat.scan(None, false, &|_| {}).unwrap();
    let third_id = model::identity(&third).unwrap();
    for path in [&f.source, &f.keeper, &third] {
        git(
            path,
            &[
                "config",
                "remote.origin.url",
                "https://example.invalid/test/copies.git",
            ],
        );
    }
    f.cat.set_keeper(&third_id, &f.other, None).unwrap();
    let reason = f.cat.removal_review(&f.id, &f.other).unwrap_err();
    assert!(reason.contains("keeper"), "{reason}");
    git(
        &third,
        &[
            "config",
            "remote.origin.url",
            "https://example.invalid/different.git",
        ],
    );
    assert!(f
        .cat
        .set_keeper(&f.id, &third_id, Some(third_id.clone()))
        .is_err());
    assert!(f
        .cat
        .removal_review(&third_id, &f.other)
        .unwrap_err()
        .contains("keeper"));
}

#[test]
fn corrupt_or_missing_keeper_record_never_implicitly_clears_a_veto() {
    let f = Fixture::shared_origin();
    f.cat.set_keeper(&f.id, &f.other, None).unwrap();
    let store = f.home.join("Keepers/keepers.json");
    let original = fs::read_to_string(&store).unwrap();
    fs::write(&store, original.replace(&f.id, &f.other)).unwrap();
    for _ in 0..2 {
        assert!(f.cat.keepers().is_err());
        assert!(f.cat.set_keeper(&f.other, &f.id, None).is_err());
        assert!(f.cat.clear_keeper(&f.id).is_err());
        assert!(f
            .cat
            .removal_review(&f.id, &f.other)
            .unwrap_err()
            .contains("Keeper"));
        if store.exists() {
            fs::rename(&store, f.home.join("missing")).unwrap();
        }
    }
}

#[test]
fn confirmed_quarantine_is_one_shot_and_recovery_requires_vacant_original() {
    let f = Fixture::new();
    let before = snapshot(&f.source);
    let keeper = snapshot(&f.keeper);
    assert!(
        f.cat.removal_review(&f.id, &f.other).is_err(),
        "Require a full verified backup"
    );
    let zip = f.backup();
    assert!(f.cat.removal_review(&f.id, &f.id).is_err());
    let draft = f.cat.removal_review(&f.id, &f.other).unwrap();
    assert_eq!(draft.source, f.source);
    assert_eq!(draft.keeper, f.keeper);
    assert_eq!(draft.archive, zip);
    assert_eq!(draft.head, git(&f.source, &["rev-parse", "HEAD"]));
    assert!(!draft.destination.exists());
    assert!(f.cat.removal_apply(&draft.id, "wrong phrase").is_err());
    assert!(f.cat.removal_apply(&draft.id, &draft.phrase).is_err());
    assert_eq!(snapshot(&f.source), before);
    assert_eq!(snapshot(&f.keeper), keeper);

    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    let receipt = f.cat.removal_apply(&plan.id, &plan.phrase).unwrap();
    assert_eq!(receipt.source, f.source);
    assert_eq!(receipt.destination, plan.destination);
    assert!(receipt.destination.starts_with(&f.home));
    assert_eq!(receipt.state, "quarantined");
    assert!(!f.source.exists());
    assert_eq!(model::identity(&receipt.destination).unwrap(), f.id);
    assert_eq!(snapshot(&receipt.destination), before);
    assert_eq!(snapshot(&f.keeper), keeper);
    assert!(f.cat.removal_apply(&plan.id, &plan.phrase).is_err());

    drop(f.cat);
    let reopened = Catalog::at(f.home.clone()).unwrap();
    assert_eq!(reopened.removals().unwrap()[0].id, receipt.id);
    let ledger = receipt.destination.parent().unwrap().join("receipt.json");
    let original = fs::read(&ledger).unwrap();
    let mut forged: serde_json::Value = serde_json::from_slice(&original).unwrap();
    let other = f.source.with_file_name("substituted");
    forged["record"]["receipt"]["source"] = serde_json::json!(other);
    fs::write(&ledger, serde_json::to_vec(&forged).unwrap()).unwrap();
    assert!(reopened.recover_checkout(&receipt.id).is_err());
    assert!(!other.exists() && !f.source.exists());
    assert_eq!(snapshot(&receipt.destination), before);
    fs::write(&ledger, original).unwrap();
    let member = receipt.destination.join("src/example.txt");
    let bytes = fs::read(&member).unwrap();
    fs::write(&member, b"unexpected new content").unwrap();
    assert!(reopened.recover_checkout(&receipt.id).is_err());
    assert!(!f.source.exists());
    assert_eq!(fs::read(&member).unwrap(), b"unexpected new content");
    fs::write(&member, bytes).unwrap();
    fs::create_dir(&f.source).unwrap();
    fs::write(f.source.join("new-work"), "replacement").unwrap();
    let replacement = snapshot(&f.source);
    assert!(reopened.recover_checkout(&receipt.id).is_err());
    assert_eq!(snapshot(&f.source), replacement);
    assert_eq!(snapshot(&receipt.destination), before);
    fs::rename(&f.source, f.source.with_file_name("new-project")).unwrap();
    let recovered = reopened.recover_checkout(&receipt.id).unwrap();
    assert_eq!(recovered.state, "restored");
    assert_eq!(snapshot(&f.source), before);
    assert_eq!(snapshot(&f.keeper), keeper);
    assert_eq!(model::identity(&f.source).unwrap(), f.id);
    assert!(!receipt.destination.exists());
    assert!(reopened.recover_checkout(&receipt.id).is_err());
    assert_eq!(
        Catalog::at(f.home).unwrap().removals().unwrap()[0].state,
        "restored"
    );
}

#[test]
fn ignored_work_and_ancestor_keep_marker_veto_confirmed_review() {
    let f = Fixture::new();
    f.backup();
    let keeper = snapshot(&f.keeper);
    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    fs::write(f.source.join("late.ignored"), b"private").unwrap();
    let after = snapshot(&f.source);
    assert!(f.cat.removal_apply(&plan.id, &plan.phrase).is_err());
    assert!(!plan.destination.exists());
    assert_eq!(snapshot(&f.source), after);
    fs::rename(f.source.join("late.ignored"), f.home.join("saved")).unwrap();
    let next = f.cat.removal_review(&f.id, &f.other).unwrap();
    let before = snapshot(&f.source);
    fs::write(f.source.parent().unwrap().join(".projectarium-keep"), b"").unwrap();
    assert!(f.cat.removal_apply(&next.id, &next.phrase).is_err());
    assert!(!next.destination.exists());
    assert_eq!(snapshot(&f.source), before);
    assert_eq!(snapshot(&f.keeper), keeper);
}

#[test]
fn damaged_backup_invalidates_confirmation() {
    let f = Fixture::new();
    let zip = f.backup();
    let before = snapshot(&f.source);
    let keeper = snapshot(&f.keeper);
    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    let mut bytes = fs::read(&zip).unwrap();
    let index = bytes.len() / 2;
    bytes[index] ^= 1;
    fs::write(zip, bytes).unwrap();
    assert!(f.cat.removal_apply(&plan.id, &plan.phrase).is_err());
    assert!(f.cat.removal_review(&f.id, &f.other).is_err());
    assert!(!plan.destination.exists());
    assert_eq!(snapshot(&f.source), before);
    assert_eq!(snapshot(&f.keeper), keeper);
}

#[test]
fn tracking_only_history_is_not_survivor_proof() {
    let f = Fixture::new();
    // A local tracking ref points to a commit with the same root tree, but
    // the keeper has neither its object nor a preserving branch. No fetch.
    let unique = git(
        &f.source,
        &[
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "tracking only",
        ],
    );
    git(
        &f.source,
        &["update-ref", "refs/remotes/origin/obsolete", &unique],
    );
    let before = snapshot(&f.source);
    let keeper = snapshot(&f.keeper);
    f.backup();
    assert!(f.cat.removal_review(&f.id, &f.other).is_err());
    assert_eq!(snapshot(&f.source), before);
    assert_eq!(snapshot(&f.keeper), keeper);
}

#[test]
fn changing_survivor_invalidates_review() {
    let f = Fixture::new();
    f.backup();
    let before = snapshot(&f.source);
    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    fs::write(f.keeper.join("src/example.txt"), b"changed work\n").unwrap();
    let keeper = snapshot(&f.keeper);
    assert!(f.cat.removal_apply(&plan.id, &plan.phrase).is_err());
    assert_eq!(snapshot(&f.source), before);
    assert_eq!(snapshot(&f.keeper), keeper);
    assert!(!plan.destination.exists());
}

#[test]
fn nested_ignored_keep_marker_blocks_review_even_with_exact_backup() {
    let f = Fixture::new();
    fs::write(f.source.join("src/.projectarium-keep"), b"").unwrap();
    let before = snapshot(&f.source);
    f.backup();
    let reason = f.cat.removal_review(&f.id, &f.other).unwrap_err();
    assert!(reason.to_lowercase().contains("keep"), "{reason}");
    assert_eq!(snapshot(&f.source), before);
}

#[test]
fn saved_stash_blocks_retirement_of_clean_worktree() {
    let f = Fixture::new();
    fs::write(f.source.join("src/example.txt"), b"private work").unwrap();
    git(&f.source, &["stash", "push", "-q", "-m", "local work"]);
    assert_eq!(
        fs::read(f.source.join("src/example.txt")).unwrap(),
        b"local fixture\n"
    );
    let before = snapshot(&f.source);
    f.backup();
    assert!(f.cat.removal_review(&f.id, &f.other).is_err());
    assert_eq!(snapshot(&f.source), before);
}

#[test]
fn squash_equivalent_trees_are_not_the_same_history() {
    let f = Fixture::new();
    let first = git(
        &f.source,
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "first"],
    );
    let second = git(
        &f.source,
        &["commit-tree", "HEAD^{tree}", "-p", &first, "-m", "second"],
    );
    let squashed = git(
        &f.keeper,
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "squashed"],
    );
    git(&f.source, &["update-ref", "refs/heads/main", &second]);
    git(&f.keeper, &["update-ref", "refs/heads/main", &squashed]);
    assert_eq!(
        git(&f.source, &["rev-parse", "HEAD^{tree}"]),
        git(&f.keeper, &["rev-parse", "HEAD^{tree}"])
    );
    f.backup();
    let before = snapshot(&f.source);
    assert!(f.cat.removal_review(&f.id, &f.other).is_err());
    assert_eq!(snapshot(&f.source), before);
}

#[test]
fn selected_root_or_descendant_root_blocks_the_entire_move() {
    let f = Fixture::new();
    f.backup();
    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    f.cat.add(f.source.join("src"), false, false).unwrap();
    assert!(f.cat.removal_apply(&plan.id, &plan.phrase).is_err());
    assert!(f.source.is_dir());
    assert!(!plan.destination.exists());
}

#[test]
fn lost_journal_key_prevents_an_unrecoverable_move() {
    let f = Fixture::new();
    f.backup();
    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    let before = snapshot(&f.source);
    fs::write(f.home.join("origin.key"), [0; 32]).unwrap();
    assert!(f.cat.removal_apply(&plan.id, &plan.phrase).is_err());
    assert_eq!(snapshot(&f.source), before);
    assert!(!plan.destination.exists());
}

#[test]
fn incomplete_catalog_restore_does_not_replace_key_or_strand_zip() {
    let f = Fixture::new();
    let before = snapshot(&f.source);
    f.backup();
    let plan = f.cat.removal_review(&f.id, &f.other).unwrap();
    let receipt = f.cat.removal_apply(&plan.id, &plan.phrase).unwrap();
    drop(f.cat);
    let path = f.home.join("origin.key");
    let saved = f.home.join("saved-key");
    fs::rename(&path, &saved).unwrap();
    let reopened = Catalog::at(f.home.clone()).unwrap();
    assert!(!path.exists());
    assert_eq!(reopened.removals().unwrap()[0].state, "unavailable");
    assert!(reopened.recover_checkout(&receipt.id).is_err());
    let zip = reopened.archives().unwrap().pop().unwrap();
    let copy = reopened.restore_archive(&zip.id, &|_| {}).unwrap();
    assert_eq!(snapshot(copy.restored.last().unwrap()), before);
    assert_eq!(snapshot(&receipt.destination), before);
    assert!(!f.source.exists() && !path.exists());
    drop(reopened);
    fs::rename(saved, path).unwrap();
    let repaired = Catalog::at(f.home).unwrap();
    repaired.recover_checkout(&receipt.id).unwrap();
    assert_eq!(snapshot(&f.source), before);
}
