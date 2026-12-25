#![cfg(windows)]

use catalog::{ArchivePlan, Catalog};
use model::PreviewMode;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

const LOCK: &str = "target/debug/.cargo-lock";

fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    let out = cmd
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join(".fixture-empty"))
        .env("GIT_OPTIONAL_LOCKS", "0")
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
    out.stdout
}

// Include empty directories, ignored data, index, objects and reflogs. None
// denotes a directory and is distinct from a zero-length file.
type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;
fn tree(root: &Path) -> Tree {
    let mut pending = vec![root.to_owned()];
    let mut result = Tree::new();
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = path.symlink_metadata().unwrap();
            assert!(!model::linked(&meta));
            let bytes = if meta.is_dir() {
                pending.push(path.clone());
                None
            } else {
                Some(fs::read(&path).unwrap())
            };
            result.insert(path.strip_prefix(root).unwrap().to_owned(), bytes);
        }
    }
    result
}

struct Fixture {
    cat: Catalog,
    root: PathBuf,
    home: PathBuf,
    id: String,
    before: Tree,
    _temp: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let base = model::plain_path(temp.path()).unwrap();
        let root = base.join("Delta & café");
        let home = base.join("state");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q"]);
        fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
        fs::write(root.join(".gitignore"), "target/\nlocal.bin\n").unwrap();
        fs::write(root.join("tracked.txt"), "committed").unwrap();
        git(
            &root,
            &["add", "--", "Cargo.toml", ".gitignore", "tracked.txt"],
        );
        git(&root, &["commit", "-qm", "fixture"]);
        fs::write(root.join("tracked.txt"), "staged").unwrap();
        git(&root, &["add", "--", "tracked.txt"]);
        fs::write(root.join("tracked.txt"), "unstaged").unwrap();
        fs::write(root.join("local.bin"), [0, 255, 19]).unwrap();
        fs::write(root.join("notes λ.txt"), "untracked").unwrap();
        fs::create_dir(root.join("empty")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join(LOCK), []).unwrap();
        let before = tree(&root);
        let cat = Catalog::at(home.clone()).unwrap();
        // Never the owner's Recycle Bin.
        let bin = base.join("bin");
        fs::create_dir(&bin).unwrap();
        cat.simulate_recycle_bin(Some(bin));
        let id = cat.add(root.clone(), false, false).unwrap().id;
        cat.scan(None, false, &|_| {}).unwrap();
        Self {
            cat,
            root,
            home,
            id,
            before,
            _temp: temp,
        }
    }
    fn plan(&self) -> ArchivePlan {
        let plan = self.cat.archive_plan(&self.id, &|_| {}).unwrap();
        assert_eq!(plan.source, self.root);
        assert!(plan.destination.starts_with(&self.home));
        assert!(!plan.destination.exists());
        assert!(plan.git.is_some());
        assert_eq!(plan.optional, [LOCK]);
        plan
    }
    fn unpublished(&self, plan: &ArchivePlan) {
        assert!(!plan.destination.exists());
        assert!(self.cat.archives().unwrap().is_empty());
        assert_eq!(tree(&self.root), self.before);
    }
}

#[test]
fn unborn_empty_and_untracked_checkouts_round_trip_without_omissions() {
    for (populated, staged) in [(false, false), (true, false), (true, true)] {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let base = model::plain_path(temp.path()).unwrap();
        let root = base.join("New & local");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q", "-b", "topic/new"]);
        if populated {
            fs::write(root.join("draft.rs"), "untracked").unwrap();
            fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
            fs::write(root.join(".gitignore"), "target/\n").unwrap();
            fs::create_dir_all(root.join("target/debug")).unwrap();
            fs::write(root.join(LOCK), []).unwrap();
        }
        if staged {
            git(&root, &["add", "draft.rs"]);
            fs::write(root.join("draft.rs"), "newer local edit").unwrap();
        }
        let before = tree(&root);
        assert_eq!(root.join(".git/index").exists(), staged);
        let home = base.join("catalog");
        let cat = Catalog::at(home.clone()).unwrap();
        let id = cat.add(root.clone(), false, false).unwrap().id;
        cat.scan(None, false, &|_| {}).unwrap();
        let plan = cat.archive_plan(&id, &|_| {}).unwrap();
        assert!(plan.git.is_some());
        assert!(plan.optional.is_empty());
        let receipt = cat.archive_apply(&plan.id, vec![], &|_| {}).unwrap();
        assert!(receipt.excluded.is_empty());
        let restored = cat.restore_archive(&receipt.id, &|_| {}).unwrap();
        let copy = &restored.restored[0];
        assert!(copy.starts_with(&home));
        if staged {
            assert_eq!(git(copy, &["show", ":draft.rs"]), b"untracked");
        }
        assert_eq!(tree(copy), before);
        assert_eq!(tree(&root), before);
        assert_eq!(
            git(copy, &["symbolic-ref", "HEAD"]),
            b"refs/heads/topic/new\n"
        );
    }
}

#[test]
fn missing_index_cannot_hide_commits_or_orphaned_objects() {
    let f = Fixture::new();
    fs::remove_file(f.root.join(".git/index")).unwrap();
    assert!(f.cat.archive_plan(&f.id, &|_| {}).is_err());
    git(&f.root, &["symbolic-ref", "HEAD", "refs/heads/new"]);
    assert!(f.cat.archive_plan(&f.id, &|_| {}).is_err());
    fs::remove_dir_all(f.root.join(".git/logs")).unwrap();
    fs::remove_dir_all(f.root.join(".git/refs/heads")).unwrap();
    assert!(f.cat.archive_plan(&f.id, &|_| {}).is_err());
    assert!(f.cat.archives().unwrap().is_empty());
}

#[test]
fn archive_navigation_checks_bundle_identity_and_zip_bytes() {
    let f = Fixture::new();
    let plan = f.plan();
    let r = f.cat.archive_apply(&plan.id, vec![], &|_| {}).unwrap();
    let folder = r.destination.parent().unwrap();
    let open = || f.cat.archive_folder(&r.id, &r.sha256);
    assert_eq!(open().unwrap(), folder);
    let mut zip = fs::read(&r.destination).unwrap();
    zip[0] ^= 1;
    fs::write(&r.destination, &zip).unwrap();
    assert!(open().is_err());
    zip[0] ^= 1;
    fs::write(&r.destination, &zip).unwrap();
    let saved = folder.with_extension("saved");
    fs::rename(folder, &saved).unwrap();
    fs::create_dir(folder).unwrap();
    let zip_file = r.destination.file_name().unwrap();
    for file in [zip_file, "manifest.json".as_ref(), "receipt.json".as_ref()] {
        fs::copy(saved.join(file), folder.join(file)).unwrap();
    }
    assert!(open().is_err());
}

#[test]
fn restore_exact_git_state_after_reopening_without_catalog_roots() {
    let f = Fixture::new();
    let plan = f.plan();
    let archive = f
        .cat
        .archive_apply(&plan.id, vec![LOCK.into()], &|_| {})
        .unwrap();
    assert_eq!(archive.destination, plan.destination);
    assert_eq!(archive.excluded, [LOCK]);
    let bytes = fs::read(&archive.destination).unwrap();
    assert_eq!(archive.bytes, bytes.len() as u64);
    assert_eq!(archive.sha256, format!("{:x}", Sha256::digest(bytes)));
    assert_eq!(tree(&f.root), f.before);
    f.cat.forget(&f.id).unwrap();
    drop(f.cat);
    let cat = Catalog::at(f.home.clone()).unwrap();
    let history = cat.archives().unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, archive.id);
    let restored = cat.restore_archive(&archive.id, &|_| {}).unwrap();
    assert_eq!(restored.restored.len(), 1);
    let path = &restored.restored[0];
    assert!(path.starts_with(&f.home));
    let mut expected = f.before.clone();
    assert_eq!(expected.remove(Path::new(LOCK)), Some(Some(vec![])));
    assert_eq!(tree(path), expected);
    assert_eq!(git(path, &["show", ":tracked.txt"]), b"staged");
    assert_eq!(git(path, &["show", "HEAD:tracked.txt"]), b"committed");
    assert_eq!(tree(&f.root), f.before);
    let again = cat.restore_archive(&archive.id, &|_| {}).unwrap();
    assert_eq!(again.restored.len(), 2);
    assert_ne!(again.restored[0], again.restored[1]);
    for copy in &again.restored {
        assert_eq!(tree(copy), expected);
    }
    let mut reopened = Catalog::at(f.home)
        .unwrap()
        .archives()
        .unwrap()
        .remove(0)
        .restored;
    let mut previous = again.restored;
    reopened.sort();
    previous.sort();
    assert_eq!(reopened, previous);
}

#[test]
fn rejects_forged_omission_and_changed_source() {
    let mut f = Fixture::new();
    let plan = f.plan();
    assert!(f
        .cat
        .archive_apply(&plan.id, vec!["local.bin".into()], &|_| {})
        .is_err());
    f.unpublished(&plan);
    let plan = f.plan();
    fs::write(f.root.join("local.bin"), [1, 255, 19]).unwrap();
    f.before = tree(&f.root);
    assert!(f.cat.archive_apply(&plan.id, vec![], &|_| {}).is_err());
    f.unpublished(&plan);
}

#[test]
fn cancel_packing_does_not_publish() {
    let f = Fixture::new();
    let plan = f.plan();
    let canceled = AtomicBool::new(false);
    let outcome = f.cat.archive_apply(&plan.id, vec![], &|stage| {
        if stage == "Packing ZIP" {
            canceled.store(true, Ordering::Release);
            f.cat.cancel_archive();
        }
    });
    assert!(canceled.load(Ordering::Acquire));
    assert!(outcome.is_err());
    f.unpublished(&plan);
}

#[test]
fn occupied_destination_survives() {
    let f = Fixture::new();
    let plan = f.plan();
    let folder = plan.destination.parent().unwrap();
    fs::create_dir_all(folder).unwrap();
    fs::write(&plan.destination, b"already here").unwrap();
    let original = tree(folder);
    assert!(f.cat.archive_apply(&plan.id, vec![], &|_| {}).is_err());
    assert_eq!(tree(folder), original);
    assert_eq!(tree(&f.root), f.before);
}

#[test]
fn work_arriving_after_packing_survives_without_publication() {
    let mut f = Fixture::new();
    let plan = f.plan();
    let outcome = f.cat.archive_apply(&plan.id, vec![], &|stage| {
        if stage == "Checking source after packing" {
            fs::write(f.root.join("late.txt"), b"work in progress").unwrap();
        }
    });
    assert!(outcome.is_err());
    f.before
        .insert("late.txt".into(), Some(b"work in progress".to_vec()));
    f.unpublished(&plan);
}

#[test]
fn default_includes_artifacts_and_corrupt_zip_cannot_restore() {
    let f = Fixture::new();
    let plan = f.plan();
    let archive = f.cat.archive_apply(&plan.id, vec![], &|_| {}).unwrap();
    assert!(archive.excluded.is_empty());
    let ok = f.cat.restore_archive(&archive.id, &|_| {}).unwrap();
    assert_eq!(tree(&ok.restored[0]), f.before);
    assert!(archive.destination.starts_with(&f.home));
    let mut bytes = fs::read(&archive.destination).unwrap();
    let midpoint = bytes.len() / 2;
    bytes[midpoint] ^= 1;
    fs::write(archive.destination, bytes).unwrap();
    assert!(f.cat.restore_archive(&archive.id, &|_| {}).is_err());
    assert_eq!(tree(&ok.restored[0]), f.before);
    assert_eq!(tree(&f.root), f.before);
}

#[test]
fn folder_history_survives_an_unrelated_incomplete_bundle() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let home = temp.path().join("state");
    let root = temp.path().join("Notes");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("README.md"), "# Folder").unwrap();
    fs::write(root.join("local.bin"), [0, 1, 255]).unwrap();
    let before = tree(&root);
    let cat = Catalog::at(home.clone()).unwrap();
    let id = cat.add(root.clone(), true, false).unwrap().id;
    cat.scan(None, false, &|_| {}).unwrap();
    let plan = cat.archive_plan(&id, &|_| {}).unwrap();
    assert!(plan.git.is_none() && plan.optional.is_empty());
    let receipt = cat.archive_apply(&plan.id, vec![], &|_| {}).unwrap();
    fs::create_dir(home.join(format!("archive-{}", uuid::Uuid::new_v4()))).unwrap();
    assert_eq!(cat.archives().unwrap().len(), 1);
    fs::create_dir(home.join("packing-interrupted")).unwrap();
    fs::create_dir(
        receipt
            .destination
            .parent()
            .unwrap()
            .join("restoring-interrupted"),
    )
    .unwrap();
    assert_eq!(cat.archive_history().unwrap().incomplete.len(), 3);
    assert!(cat.restore_archive("../outside", &|_| {}).is_err());
    assert!(cat
        .restore_archive(&receipt.id, &|_| cat.cancel_archive())
        .is_err());
    assert!(cat.archives().unwrap()[0].restored.is_empty());
    let recovered = cat.restore_archive(&receipt.id, &|_| {}).unwrap();
    assert_eq!(tree(&recovered.restored[0]), before);
    assert_eq!(tree(&root), before);
}

#[test]
fn legacy_catalog_remains_readable_without_creating_or_moving_bundles() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = tmp.path().join("Notes");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("README.md"), "Synthetic folder").unwrap();
    let before = tree(&root);
    let seed = Catalog::at(tmp.path().join("seed")).unwrap();
    let checkout = seed.add(root.clone(), true, false).unwrap().id;
    seed.scan(None, false, &|_| {}).unwrap();
    let plan = seed.archive_plan(&checkout, &|_| {}).unwrap();
    assert!(!seed.archive_location().exists());
    let mut old = seed.archive_apply(&plan.id, vec![], &|_| {}).unwrap();

    // Construct the pre-upgrade layout from synthetic bytes. No bundle moves.
    let home = tmp.path().join("state");
    let cat = Catalog::at(home.clone()).unwrap();
    let name = format!("archive-{}", old.id);
    let legacy = home.join(&name);
    fs::create_dir(&legacy).unwrap();
    // Before PA-I72 every bundle's ZIP was `project.zip`.
    fs::copy(
        old.destination.parent().unwrap().join("manifest.json"),
        legacy.join("manifest.json"),
    )
    .unwrap();
    fs::copy(&old.destination, legacy.join("project.zip")).unwrap();
    old.destination = legacy.join("project.zip");
    old.bundle_id = None;
    fs::write(
        legacy.join("receipt.json"),
        serde_json::to_vec(&old).unwrap(),
    )
    .unwrap();
    let original = tree(&legacy);
    assert_eq!(cat.archive_location(), home.join("Archives"));
    assert_eq!(cat.archives().unwrap()[0].destination, old.destination);
    assert_eq!(cat.archive_folder(&old.id, &old.sha256).unwrap(), legacy);
    assert!(cat.verify_archive(&old.id).unwrap());
    assert!(cat
        .verify_archive(&uuid::Uuid::new_v4().to_string())
        .is_err());
    assert_eq!(tree(&legacy), original);
    assert!(!cat.archive_location().exists());
    let restored = cat.restore_archive(&old.id, &|_| {}).unwrap();
    assert!(restored.restored[0].starts_with(&legacy));
    assert_eq!(tree(&restored.restored[0]), before);
    assert!(!cat.archive_location().exists());

    let id = cat.add(root.clone(), true, false).unwrap().id;
    cat.scan(None, false, &|_| {}).unwrap();
    let next = cat.archive_plan(&id, &|_| {}).unwrap();
    let new = cat.archive_apply(&next.id, vec![], &|_| {}).unwrap();
    // PA-I72: the ZIP carries the project's name and the date.
    assert_eq!(
        new.destination,
        cat.archive_location()
            .join(format!("archive-{}", new.id))
            .join(catalog::zip_name(&root, &new_date(&new.destination)))
    );
    let reopened = Catalog::at(home).unwrap();
    assert_eq!(reopened.archives().unwrap().len(), 2);
    assert!(reopened.verify_archive(&old.id).unwrap());
    assert!(reopened.verify_archive(&new.id).unwrap());
    let duplicate = cat.archive_location().join(&name);
    fs::create_dir(&duplicate).unwrap();
    let history = reopened.archive_history().unwrap();
    assert_eq!(history.receipts.len(), 1);
    assert_eq!(history.receipts[0].id, new.id);
    assert!(history.incomplete.contains(&legacy) && history.incomplete.contains(&duplicate));
    assert!(cat.restore_archive(&old.id, &|_| {}).is_err());
    assert!(cat.verify_archive(&old.id).is_err());
    assert_eq!(tree(&root), before);
}

#[test]
fn replacing_managed_folder_invalidates_review() {
    let f = Fixture::new();
    let storage = f.cat.archive_location();
    fs::create_dir(&storage).unwrap();
    let plan = f.plan();
    fs::rename(&storage, f.home.join("previous")).unwrap();
    fs::create_dir(&storage).unwrap();
    assert!(f.cat.archive_apply(&plan.id, vec![], &|_| {}).is_err());
    assert!(tree(&storage).is_empty());
    f.unpublished(&plan);
}

#[test]
fn redirected_managed_directory_is_not_followed() {
    let f = Fixture::new();
    let plan = f.plan();
    let sink = f.home.join("outside");
    fs::create_dir(&sink).unwrap();
    let status=Command::new("powershell.exe").current_dir(&f.home)
        .args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path 'Archives' -Target (Resolve-Path 'outside').Path -ErrorAction Stop | Out-Null"])
        .status().unwrap();
    assert!(status.success());
    assert!(f.cat.archive_history().is_err());
    assert!(f.cat.archive_apply(&plan.id, vec![], &|_| {}).is_err());
    assert!(f.cat.archive_plan(&f.id, &|_| {}).is_err());
    assert!(f.cat.verify_archive(&plan.id).is_err());
    assert!(f.cat.restore_archive(&plan.id, &|_| {}).is_err());
    assert!(tree(&sink).is_empty());
    assert_eq!(tree(&f.root), f.before);
}

#[test]
fn secret_files_stay_out_of_the_archive() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let base = model::plain_path(temp.path()).unwrap();
    let root = base.join("service");
    fs::create_dir_all(root.join("config")).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    fs::write(root.join("main.rs"), "fn main() {}").unwrap();
    fs::write(root.join(".env"), "TOKEN=fixture-only").unwrap();
    fs::write(root.join(".env.local"), "TOKEN=fixture-only").unwrap();
    fs::write(root.join(".env.example"), "TOKEN=").unwrap();
    fs::write(root.join("config/server.key"), "fixture").unwrap();
    let cat = Catalog::at(base.join("catalog")).unwrap();
    let id = cat.add(root.clone(), false, false).unwrap().id;
    cat.scan(None, false, &|_| {}).unwrap();
    let plan = cat.archive_plan(&id, &|_| {}).unwrap();
    assert_eq!(
        plan.secrets,
        [".env", ".env.local", "config/server.key"],
        "{plan:?}"
    );
    let receipt = cat.archive_apply(&plan.id, vec![], &|_| {}).unwrap();
    assert_eq!(
        receipt.excluded,
        [".env", ".env.local", "config/server.key"]
    );
    let restored = cat.restore_archive(&receipt.id, &|_| {}).unwrap();
    let copy = &restored.restored[0];
    assert!(copy.join("main.rs").exists() && copy.join(".env.example").exists());
    assert!(!copy.join(".env").exists() && !copy.join("config/server.key").exists());
    // The project folder keeps its secrets.
    assert!(root.join(".env").exists());
}

/// PA-I72, the owner's archive: Clean or Deep clean, then a verified ZIP in
/// archive storage, then the project folder is deleted. Secrets go into the
/// ZIP when the folder goes, so nothing but rebuildable output is lost.
#[test]
fn archive_cleans_packs_and_deletes_the_project_folder() {
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let f = Fixture::new();
        fs::write(f.root.join(".env"), "SECRET=1").unwrap();
        let outcome = f
            .cat
            .archive_project(&f.id, Some(mode), true, &|_| {})
            .unwrap();
        assert!(outcome.removed && outcome.left.is_none(), "{outcome:?}");
        assert!(!f.root.exists());
        assert!(outcome.receipt.destination.is_file());
        let manifest: serde_json::Value = serde_json::from_slice(
            &fs::read(outcome.receipt.destination.with_file_name("manifest.json")).unwrap(),
        )
        .unwrap();
        let packed = manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["path"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let has = |p: &str| packed.iter().any(|m| m == p);
        // Source and untracked notes go in; Git data, build output and
        // private files stay out. Private files are kept beside the ZIP.
        assert!(has("tracked.txt") && has("notes λ.txt") && has("Cargo.toml"));
        assert!(!packed
            .iter()
            .any(|p| p.starts_with(".git") && p != ".gitignore"));
        assert!(
            !has(".env") && !packed.iter().any(|p| p.starts_with("target")),
            "{packed:?}"
        );
        let private = outcome.private.as_ref().unwrap();
        assert_eq!(
            fs::read_to_string(private.join(".env")).unwrap(),
            "SECRET=1"
        );
        assert!(outcome.omitted.iter().any(|o| o.path == ".git" && !o.keep));
        assert!(outcome
            .omitted
            .iter()
            .any(|o| o.path == "target" && !o.keep));
        // Clean keeps ignored data such as logs; Deep clean leaves it out.
        assert_eq!(
            has("local.bin"),
            mode == PreviewMode::Artifacts,
            "{packed:?}"
        );
        // What Deep clean left out is recoverable, as one Recycle Bin item.
        let binned: Vec<_> = fs::read_dir(f.home.with_file_name("bin"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        if mode == PreviewMode::Squeaky {
            assert_eq!(binned.len(), 1, "{binned:?}");
            assert_eq!(fs::read(binned[0].join("local.bin")).unwrap(), [0, 255, 19]);
        } else {
            assert!(binned.is_empty(), "{binned:?}");
        }
        assert!(f.cat.detail(&f.id).is_err());
    }
}

/// Ignored files that are neither in the ZIP nor recyclable keep the folder:
/// they would otherwise be lost for good.
// scenario: archive.feature: Left-out files that cannot be recycled keep the folder
#[test]
fn archive_keeps_the_folder_when_left_out_files_cannot_be_recycled() {
    let f = Fixture::new();
    f.cat.simulate_recycle_bin(None);
    let outcome = f
        .cat
        .archive_project(&f.id, Some(PreviewMode::Squeaky), true, &|_| {})
        .unwrap();
    assert!(!outcome.removed && outcome.left.is_none(), "{outcome:?}");
    assert!(outcome
        .kept
        .as_deref()
        .is_some_and(|k| k.contains("Recycle Bin")));
    assert!(outcome.receipt.destination.is_file());
    assert_eq!(tree(&f.root), f.before);
}

/// A file that appears while the ZIP is being made is not in it: the project
/// goes back to its place, whole, and says why.
// scenario: archive.feature: A project that changes while it is packed stays where it was
#[test]
fn archive_puts_a_project_changed_while_packing_back() {
    let f = Fixture::new();
    let late = f.root.join("late.txt");
    let outcome = f
        .cat
        .archive_project(&f.id, Some(PreviewMode::Artifacts), true, &|step| {
            if step.starts_with("Deleting") {
                fs::write(&late, "new work").unwrap();
            }
        })
        .unwrap();
    assert!(!outcome.removed && outcome.left.is_none(), "{outcome:?}");
    assert!(outcome
        .kept
        .as_deref()
        .is_some_and(|k| k.contains("changed while it was packed")));
    assert_eq!(fs::read_to_string(&late).unwrap(), "new work");
    fs::remove_file(&late).unwrap();
    assert_eq!(tree(&f.root), f.before);
    let beside: Vec<_> = fs::read_dir(f.root.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains(".archived-"))
        .collect();
    assert!(beside.is_empty(), "{beside:?}");
}

/// A commit made on a detached HEAD is on no branch and still counts as
/// history that exists only in this folder.
#[test]
fn archive_warns_about_commits_on_a_detached_head() {
    let f = Fixture::new();
    git(&f.root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&f.root, &["checkout", "-q", "--detach"]);
    let preview = f.cat.archive_preview(&f.id, &|_| {}).unwrap();
    assert!(preview.history.is_none(), "{:?}", preview.history);
    git(&f.root, &["commit", "-qm", "detached"]);
    let preview = f.cat.archive_preview(&f.id, &|_| {}).unwrap();
    assert!(preview
        .history
        .as_deref()
        .is_some_and(|h| h.contains("1 commit not pushed")));
}

/// Without deletion the project stays and secrets stay out of the ZIP.
#[test]
fn archive_without_deletion_keeps_the_folder() {
    let f = Fixture::new();
    fs::write(f.root.join(".env"), "SECRET=1").unwrap();
    let outcome = f.cat.archive_project(&f.id, None, false, &|_| {}).unwrap();
    assert!(!outcome.removed && outcome.cleaned.is_none());
    assert!(f.root.join(".env").is_file() && f.root.join(LOCK).exists());
    assert!(outcome.receipt.excluded.contains(&".env".to_string()));
}

/// PA-I72: what cannot be packed is left out and listed, not an error. A
/// nested repository with nowhere to fetch from keeps the folder; a link is
/// left out; a huge package folder never counts toward the file limit.
#[test]
fn archive_leaves_out_what_it_cannot_pack_and_explains() {
    let f = Fixture::new();
    // 120,000 installed package files: far past the ZIP's file limit.
    let modules = f.root.join("web/node_modules/pkg");
    fs::create_dir_all(&modules).unwrap();
    fs::write(f.root.join("web/package.json"), "{}").unwrap();
    for n in 0..120 {
        let dir = modules.join(format!("d{n}"));
        fs::create_dir(&dir).unwrap();
        for m in 0..1000 {
            fs::write(dir.join(format!("{m}.js")), "x").unwrap();
        }
    }
    let outside = f.root.parent().unwrap().join("outside");
    fs::create_dir(&outside).unwrap();
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(f.root.join("linked"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(status.status.success());
    let vendor = f.root.join("vendor/lib");
    fs::create_dir_all(&vendor).unwrap();
    git(&vendor, &["init", "-q"]);
    fs::write(vendor.join("lib.c"), "int x;").unwrap();
    // Its own commit, with no remote: the only copy of that history.
    git(&vendor, &["add", "lib.c"]);
    git(&vendor, &["commit", "-qm", "local"]);
    let preview = f.cat.archive_preview(&f.id, &|_| {}).unwrap();
    let reason = |p: &str| preview.omitted.iter().find(|o| o.path == p).cloned();
    assert!(
        reason("web/node_modules").is_some_and(|o| !o.keep),
        "{preview:?}"
    );
    assert!(reason("linked").is_some_and(|o| !o.keep));
    assert!(reason("vendor/lib/.git").is_some_and(|o| o.keep));
    assert!(!preview.removable);
    assert!(preview
        .history
        .as_deref()
        .is_some_and(|h| h.contains("not pushed")));
    let outcome = f
        .cat
        .archive_project(&f.id, Some(PreviewMode::Artifacts), true, &|_| {})
        .unwrap();
    assert!(!outcome.removed);
    assert!(outcome
        .kept
        .as_deref()
        .is_some_and(|k| k.contains("vendor/lib/.git")));
    assert!(f.root.join("tracked.txt").is_file() && outside.exists());
    assert!(outcome.receipt.destination.is_file());
}

/// PA-I72: a project folder open in another program is not an error. The
/// ZIP is kept, the program is named when Windows can tell, and the folder
/// is deleted once it is closed.
#[test]
fn archive_waits_for_a_folder_in_use_then_deletes_it() {
    let f = Fixture::new();
    let held = File::open(f.root.join("tracked.txt")).unwrap();
    let outcome = f
        .cat
        .archive_project(&f.id, Some(PreviewMode::Squeaky), true, &|_| {})
        .unwrap();
    assert!(outcome.in_use && !outcome.removed, "{outcome:?}");
    assert!(outcome
        .kept
        .as_deref()
        .is_some_and(|k| k.contains("Delete folder")));
    assert!(f.root.join("tracked.txt").is_file());
    let names = catalog::holders::holders(&f.root);
    assert!(!names.is_empty(), "the test process holds a file");
    drop(held);
    let again = f
        .cat
        .archive_delete(&f.id, &outcome.receipt.id, &|_| {})
        .unwrap();
    assert!(again.removed, "{again:?}");
    assert!(!f.root.exists());
}

// scenario: archive.feature: Archive while a background check is running
#[test]
fn archive_waits_for_a_background_check_instead_of_failing() {
    let f = Fixture::new();
    let held = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(f.home.join("writer.lock"))
        .unwrap();
    held.lock().unwrap();
    let check = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(700));
        drop(held);
    });
    f.cat.archive_preview(&f.id, &|_| ()).unwrap();
    check.join().unwrap();
}

/// The date part of a `YYYYMMDD-<project>.zip` name.
fn new_date(zip: &Path) -> String {
    zip.file_name().unwrap().to_string_lossy()[..8].to_string()
}

/// PA-I72: ZIPs are named for long-term storage, `YYYYMMDD-<project>.zip`:
/// safe for Windows, and unique when one project is archived twice on the
/// same day.
#[test]
fn zips_are_named_by_date_and_project() {
    let d = "20261222";
    assert_eq!(
        catalog::zip_name(Path::new(r"C:\p\projectarium"), d),
        "20261222-projectarium.zip"
    );
    assert_eq!(
        catalog::zip_name(Path::new(r"C:\p\my app"), d),
        "20261222-my app.zip"
    );
    assert_eq!(
        catalog::zip_name(Path::new(r"C:\p\a:b?c."), d),
        "20261222-a-b-c.zip"
    );
    assert_eq!(
        catalog::zip_name(Path::new(r"C:\p\CON"), d),
        "20261222-CON-project.zip"
    );
    assert_eq!(
        catalog::zip_name(Path::new(r"C:\"), d),
        "20261222-project.zip"
    );
    let f = Fixture::new();
    let first = f
        .cat
        .archive_project(&f.id, Some(PreviewMode::Artifacts), false, &|_| {})
        .unwrap();
    let second = f
        .cat
        .archive_project(&f.id, Some(PreviewMode::Artifacts), false, &|_| {})
        .unwrap();
    let a = first
        .receipt
        .destination
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let b = second
        .receipt
        .destination
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let project = f.root.file_name().unwrap().to_string_lossy().into_owned();
    assert!(a[..8].bytes().all(|c| c.is_ascii_digit()), "{a}");
    assert_eq!(&a[8..], format!("-{project}.zip"));
    assert_eq!(b, a.replace(".zip", "-2.zip"));
    assert!(f.cat.verify_archive(&second.receipt.id).unwrap());
    assert_eq!(f.cat.archives().unwrap().len(), 2);
}

/// Turns a bundle back into the layout made before PA-I72: `project.zip`,
/// archived at `finished`, with the receipt naming `receipt_zip`.
fn as_before_dated_names(destination: &Path, finished: i64, receipt_zip: &str) {
    let base = destination.parent().unwrap();
    fs::rename(destination, base.join("project.zip")).unwrap();
    let path = base.join("receipt.json");
    let mut r: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    r["destination"] = serde_json::json!(base.join(receipt_zip));
    r["finished"] = serde_json::json!(finished);
    fs::write(&path, serde_json::to_vec(&r).unwrap()).unwrap();
}

/// PA-I73: archives made before PA-I72 are renamed once to
/// `YYYYMMDD-<project>.zip`, dated the day they were archived, and still
/// list, verify, restore and show in the Archive section.
#[test]
fn older_archives_take_the_dated_name_once() {
    let f = Fixture::new();
    let made: Vec<_> = (0..4)
        .map(|_| {
            f.cat
                .archive_project(&f.id, Some(PreviewMode::Artifacts), false, &|_| {})
                .unwrap()
                .receipt
        })
        .collect();
    // Noon UTC on 2025-12-22: the same local day in nearly every time zone.
    let noon = 1_766_404_800;
    as_before_dated_names(&made[0].destination, noon, "project.zip");
    as_before_dated_names(&made[1].destination, noon, "project.zip");
    // Stopped after the receipt was updated, before the ZIP was renamed.
    as_before_dated_names(&made[2].destination, noon, "20251221-stopped.zip");
    let untouched = made[3].destination.clone();
    assert!(f.cat.archives().unwrap().len() < 4);

    let mut renamed = f.cat.migrate_archive_names().unwrap();
    renamed.sort();
    assert_eq!(renamed.len(), 3, "{renamed:?}");
    let project = catalog::zip_name(&f.root, "20251222");
    let names: Vec<_> = renamed
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(
        names,
        [
            "20251221-stopped.zip".to_string(),
            project.replace(".zip", "-2.zip"),
            project.clone(),
        ]
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
    );
    for r in &made {
        let base = f.cat.archive_location().join(format!("archive-{}", r.id));
        assert!(!base.join("project.zip").exists());
        assert!(!base.join("receipt.json.renaming").exists());
        assert!(f.cat.verify_archive(&r.id).unwrap());
    }
    assert!(untouched.is_file());
    let listed = f.cat.archives().unwrap();
    assert_eq!(listed.len(), 4);
    assert!(listed.iter().all(|r| r.destination.is_file()));
    let shelf = f.cat.shelf().unwrap();
    assert_eq!(shelf.archives.iter().filter(|a| a.bundle).count(), 4);
    assert!(shelf
        .archives
        .iter()
        .any(|a| a.relative.ends_with(&format!("/{project}"))));
    let restored = f.cat.restore_archive(&made[0].id, &|_| {}).unwrap();
    assert!(restored.restored[0].is_dir());
    // A second run finds nothing left to rename.
    assert!(f.cat.migrate_archive_names().unwrap().is_empty());
}
