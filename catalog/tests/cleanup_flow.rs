//! PA-8.1: one review, one confirmation, no typed codes. Disposable fixtures only.
#![cfg(windows)]
use catalog::{Catalog, CHANGED};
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

#[test]
fn unselected_warnings_do_not_change_how_clean_is_confirmed() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("studio");
    project(&path, true);
    // A tracked file inside node_modules: that folder is excluded with a
    // warning. (A Python environment is deleted whole; see below.)
    fs::write(path.join("node_modules/notes.txt"), "keep").unwrap();
    git(&path, &["add", "-f", "node_modules/notes.txt"]);
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    assert!(!plan.warnings.is_empty(), "{plan:?}");
    assert!(plan.direct_confirmation, "{plan:?}");
    let chosen = ids(&plan, |e| e.source.ends_with(".venv"));
    assert_eq!(chosen.len(), 1);
    // Verified output is never confirmed as a risky item.
    assert!(cat
        .confirm_cleanup(
            plan.operation_id.clone(),
            chosen.clone(),
            chosen.clone(),
            |_, _, _| {}
        )
        .is_err());
    let receipt = cat
        .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
        .unwrap();
    assert!(receipt.permanent);
    assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
    assert!(!path.join(".venv").exists());
    assert_eq!(
        fs::read_to_string(path.join("node_modules/notes.txt")).unwrap(),
        "keep"
    );
    let history = cat.cleanup_history().unwrap();
    assert_eq!(history.deletions.len(), 1);
    assert_eq!(history.incomplete, 0);
    assert!(history.moves.is_empty());
}

#[test]
fn deep_clean_deletes_everything_gitignore_matches_even_before_a_first_commit() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("hexconvert");
    fs::create_dir_all(path.join("dist/assets")).unwrap();
    fs::create_dir_all(path.join("dist/empty")).unwrap();
    fs::create_dir_all(path.join("src")).unwrap();
    fs::write(path.join(".gitignore"), "dist/\n*.log\n.env\n").unwrap();
    fs::write(path.join("dist/index.html"), "<p>built</p>").unwrap();
    fs::write(path.join("dist/assets/app-1a2b.js"), "built()").unwrap();
    fs::write(path.join("dist/assets/.hidden-cache"), "x").unwrap();
    fs::write(path.join("debug-run.log"), "log").unwrap();
    fs::write(path.join("src/trace.log"), "log").unwrap();
    fs::write(path.join(".env"), "TOKEN=fixture").unwrap();
    fs::write(path.join("src/main.rs"), "fn main() {}").unwrap();
    fs::write(path.join("notes.txt"), "mine").unwrap();
    // No first commit: nothing staged, nothing committed.
    git(&path, &["init", "-q", "-b", "main"]);
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let plan = cat.cleanup_options(vec![id], PreviewMode::Squeaky).unwrap();
    let names = plan
        .entries
        .iter()
        .map(|e| {
            e.source
                .strip_prefix(&path)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        names,
        ["debug-run.log", "dist", "src/trace.log"]
            .map(String::from)
            .into(),
        "{plan:?}"
    );
    let all = ids(&plan, |_| true);
    // Ignored files must still be named as one batch.
    assert!(cat
        .confirm_cleanup(plan.operation_id.clone(), all.clone(), vec![], |_, _, _| {})
        .is_err());
    let receipt = cat
        .confirm_cleanup(
            plan.operation_id.clone(),
            all.clone(),
            all.clone(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(receipt.permanent);
    assert!(
        receipt.items.iter().all(|i| i.status == "recycled"),
        "{receipt:?}"
    );
    assert!(!path.join("dist").exists());
    assert!(!path.join("debug-run.log").exists() && !path.join("src/trace.log").exists());
    assert_eq!(
        fs::read_to_string(path.join(".env")).unwrap(),
        "TOKEN=fixture"
    );
    assert!(path.join("src/main.rs").exists() && path.join("notes.txt").exists());
    assert!(path.join(".git").is_dir());
    assert_eq!(cat.cleanup_history().unwrap().deletions.len(), 3);
    assert!(cat
        .confirm_cleanup(plan.operation_id, all.clone(), all, |_, _, _| {})
        .is_err());
}

#[test]
fn deep_clean_keeps_tracked_files_and_private_names_inside_ignored_folders() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("site");
    fs::create_dir_all(path.join("out")).unwrap();
    fs::create_dir_all(path.join("cache")).unwrap();
    fs::write(path.join(".gitignore"), "out/\ncache/\n").unwrap();
    fs::write(path.join("out/keep.txt"), "tracked").unwrap();
    fs::write(path.join("out/page.html"), "built").unwrap();
    fs::write(path.join("cache/.env.local"), "SECRET=1").unwrap();
    fs::write(path.join("cache/blob.bin"), "cache").unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    git(&path, &["add", ".gitignore"]);
    git(&path, &["add", "-f", "out/keep.txt"]);
    git(&path, &["commit", "-qm", "baseline"]);
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let plan = cat.cleanup_options(vec![id], PreviewMode::Squeaky).unwrap();
    let all = ids(&plan, |_| true);
    assert_eq!(all.len(), 2, "{plan:?}");
    let receipt = cat
        .confirm_cleanup(plan.operation_id, all.clone(), all, |_, _, _| {})
        .unwrap();
    assert!(
        receipt.items.iter().all(|i| i.status == "recycled"),
        "{receipt:?}"
    );
    // Mixed folders are cleaned file by file around what must stay.
    assert!(!path.join("out/page.html").exists() && !path.join("cache/blob.bin").exists());
    assert_eq!(
        fs::read_to_string(path.join("out/keep.txt")).unwrap(),
        "tracked"
    );
    assert_eq!(
        fs::read_to_string(path.join("cache/.env.local")).unwrap(),
        "SECRET=1"
    );
}

#[test]
fn a_review_left_open_is_rebuilt_silently_unless_a_selected_item_changed() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("studio");
    project(&path, true);
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();

    // Unchanged: confirming an expired review just works.
    let plan = cat
        .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
        .unwrap();
    let venv = ids(&plan, |e| e.source.ends_with(".venv"));
    cat.expire_cleanup_review();
    let receipt = cat
        .confirm_cleanup(plan.operation_id, venv, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
    assert!(!path.join(".venv").exists() && path.join("node_modules").exists());

    // Changed so that it no longer qualifies (a file inside is now staged):
    // nothing is deleted and the caller is told to look again. A rewrite of
    // the folder's contents alone does not count (PA-I71).
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    let modules = ids(&plan, |e| e.source.ends_with("node_modules"));
    cat.expire_cleanup_review();
    git(&path, &["add", "-f", "node_modules/demo/index.js"]);
    // PA-I72: that item is reported on its own; nothing is deleted.
    let receipt = cat
        .confirm_cleanup(plan.operation_id, modules, vec![], |_, _, _| {})
        .unwrap();
    assert!(
        receipt.items.iter().all(|i| i.status == "blocked"),
        "{receipt:?}"
    );
    assert!(path.join("node_modules/demo/index.js").exists());
}

#[test]
fn forty_projects_share_one_review_and_a_failure_stays_in_its_project() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let paths = (0..40)
        .map(|n| {
            let path = root.join(format!("app-{n:02}"));
            project(&path, false);
            path
        })
        .collect::<Vec<_>>();
    // One project with nothing to clean.
    let empty = root.join("plain");
    fs::create_dir_all(&empty).unwrap();
    git(&empty, &["init", "-q", "-b", "main"]);
    git(&empty, &["commit", "--allow-empty", "-qm", "baseline"]);
    let cat = catalog(temp.path(), &root);
    let mut all = paths
        .iter()
        .map(|p| identity(p).unwrap())
        .collect::<Vec<_>>();
    all.push(identity(&empty).unwrap());
    let seen = std::cell::Cell::new(0);
    let (plan, snapshot) = cat
        .cleanup_inspection(all, PreviewMode::Artifacts, |_, total, _| {
            assert_eq!(total, 41);
            seen.set(seen.get() + 1);
        })
        .unwrap();
    assert_eq!(seen.get(), 41);
    assert_eq!(snapshot.projects.len(), 41);
    assert_eq!(plan.entries.len(), 40, "{:?}", plan.warnings);
    assert!(plan.direct_confirmation);
    let locked = paths[2].join("node_modules/demo/index.js");
    let hold = std::cell::RefCell::new(None);
    let receipt = cat
        .confirm_cleanup(
            plan.operation_id.clone(),
            ids(&plan, |_| true),
            vec![],
            |n, _, _| {
                if n == 1 {
                    *hold.borrow_mut() = Some(
                        fs::File::options()
                            .read(true)
                            .share_mode(0)
                            .open(&locked)
                            .unwrap(),
                    );
                }
            },
        )
        .unwrap();
    drop(hold);
    let deleted = receipt
        .items
        .iter()
        .filter(|i| i.status == "deleted")
        .count();
    assert_eq!(deleted, 39, "{receipt:?}");
    let failed = receipt
        .items
        .iter()
        .find(|i| i.status != "deleted")
        .unwrap();
    assert!(failed.entry.source.starts_with(&paths[2]));
    assert!(locked.exists());
    assert!(!paths[39].join("node_modules").exists());
    assert_eq!(cat.cleanup_history().unwrap().deletions.len(), 39);
}

#[test]
fn switching_between_clean_and_deep_clean_keeps_both_reviews_usable() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    fs::write(path.join("notes.tmp"), "scratch").unwrap();
    let other = root.join("other");
    project(&other, false);
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let clean = cat
        .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
        .unwrap();
    let deep = cat
        .cleanup_options(vec![id.clone()], PreviewMode::Squeaky)
        .unwrap();
    assert!(deep.entries.len() > clean.entries.len(), "{deep:?}");
    // The Clean review opened first is still confirmable after Deep clean.
    let receipt = cat
        .confirm_cleanup(
            clean.operation_id.clone(),
            ids(&clean, |_| true),
            vec![],
            |_, _, _| {},
        )
        .unwrap();
    assert!(receipt.items.iter().all(|i| i.status == "deleted"));
    assert!(path.join("notes.tmp").exists());
    // A third review for other projects drops the standby draft.
    let a = cat
        .cleanup_options(vec![id.clone()], PreviewMode::Squeaky)
        .unwrap();
    cat.cleanup_options(vec![identity(&other).unwrap()], PreviewMode::Artifacts)
        .unwrap();
    let all = ids(&a, |_| true);
    assert!(cat
        .confirm_cleanup(a.operation_id, all.clone(), all, |_, _, _| {})
        .is_err());
}

#[test]
fn deep_clean_recycles_ignored_items_and_deletes_build_output() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    fs::write(path.join("notes.tmp"), "scratch").unwrap();
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let plan = cat.cleanup_options(vec![id], PreviewMode::Squeaky).unwrap();
    assert!(plan
        .entries
        .iter()
        .any(|e| e.source.ends_with("notes.tmp") && e.recycle));
    assert!(plan
        .entries
        .iter()
        .any(|e| e.source.ends_with("node_modules") && !e.recycle));
    let all = ids(&plan, |_| true);
    let risky = ids(&plan, |e| !e.recommended);
    let receipt = cat
        .confirm_cleanup(plan.operation_id, all, risky, |_, _, _| {})
        .unwrap();
    let status = |name: &str| {
        receipt
            .items
            .iter()
            .find(|i| i.entry.source.ends_with(name))
            .map(|i| (i.status.as_str(), i.reclaimed_bytes))
            .unwrap()
    };
    assert_eq!(status("notes.tmp"), ("recycled", 0), "{receipt:?}");
    assert_eq!(status("node_modules").0, "deleted");
    assert!(!path.join("notes.tmp").exists());
    let bin = fs::read_dir(temp.path().join("recycle-bin"))
        .unwrap()
        .count();
    assert_eq!(bin, 1);
    let history = cat.cleanup_history().unwrap();
    assert!(history.deletions.iter().any(|d| d.recycled));
}

#[test]
fn deep_clean_keeps_items_the_recycle_bin_refuses() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    fs::write(path.join("notes.tmp"), "scratch").unwrap();
    let cat = catalog(temp.path(), &root);
    cat.simulate_recycle_bin(None);
    let id = identity(&path).unwrap();
    let plan = cat.cleanup_options(vec![id], PreviewMode::Squeaky).unwrap();
    let pick = ids(&plan, |e| !e.recommended);
    let receipt = cat
        .confirm_cleanup(plan.operation_id, pick.clone(), pick, |_, _, _| {})
        .unwrap();
    assert!(
        receipt.items.iter().all(|i| i.status == "blocked"),
        "{receipt:?}"
    );
    assert_eq!(
        fs::read_to_string(path.join("notes.tmp")).unwrap(),
        "scratch"
    );
}

#[test]
fn python_environments_are_deleted_whole_by_marker_in_clean_and_deep_clean() {
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = temp.path().join("work");
        let path = root.join("analysis");
        project(&path, true);
        // Ordinary package metadata and a module named keys are safe.
        fs::create_dir_all(path.join(".venv/Lib/site-packages/keys")).unwrap();
        fs::write(path.join(".venv/Lib/site-packages/keys/__init__.py"), "").unwrap();
        fs::write(path.join(".venv/.gitignore"), "*").unwrap();
        fs::write(path.join(".venv/notes.txt"), "scratch").unwrap();
        // A conda environment, not named like one and not ignored.
        let conda = path.join("tools/py311");
        fs::create_dir_all(conda.join("conda-meta")).unwrap();
        fs::write(conda.join("conda-meta/history"), "==> 2026 <==\n").unwrap();
        fs::write(conda.join("python.exe"), b"MZfixture").unwrap();
        // A folder named env without a marker is ordinary project content.
        fs::create_dir_all(path.join("env")).unwrap();
        fs::write(path.join("env/settings.txt"), "mine").unwrap();
        // A tracked environment stays.
        let kept = path.join("pinned");
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("pyvenv.cfg"), "home = C:\\Python312\n").unwrap();
        git(&path, &["add", "pinned/pyvenv.cfg"]);
        git(&path, &["commit", "-qm", "pinned"]);
        let cat = catalog(temp.path(), &root);
        let id = identity(&path).unwrap();
        let plan = cat.cleanup_options(vec![id], mode).unwrap();
        let envs = ids(&plan, |e| {
            e.source.ends_with(".venv") || e.source.ends_with("py311")
        });
        assert_eq!(envs.len(), 2, "{mode:?} {plan:?}");
        assert!(plan
            .entries
            .iter()
            .filter(|e| envs.contains(&e.id))
            .all(|e| e.recommended && e.directory));
        assert!(!plan.entries.iter().any(|e| e.source.ends_with("pinned")));
        let receipt = cat
            .confirm_cleanup(plan.operation_id, envs, vec![], |_, _, _| {})
            .unwrap();
        assert!(
            receipt.items.iter().all(|i| i.status == "deleted"),
            "{receipt:?}"
        );
        assert!(!path.join(".venv").exists() && !conda.exists());
        assert!(path.join("tools").is_dir());
        assert!(path.join("env/settings.txt").exists());
        assert!(kept.join("pyvenv.cfg").exists());
    }
}

#[test]
fn generated_package_names_do_not_veto_the_unit_but_local_data_stays() {
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let temp = tempfile::tempdir_in(fixture_base()).unwrap();
        let root = temp.path().join("work");
        let path = root.join("app");
        project(&path, true);
        for name in [
            "node_modules/demo/.ENV.local",
            "node_modules/demo/test.pem",
            "node_modules/demo/schema.sql",
            "node_modules/demo/credentials.json",
            ".venv/Lib/data.sqlite3",
            ".env",
        ] {
            fs::write(path.join(name), "fixture").unwrap();
        }
        let cat = catalog(temp.path(), &root);
        let plan = cat
            .cleanup_inventory(vec![identity(&path).unwrap()], mode, |_, _, _| {})
            .unwrap()
            .0;
        let selected = ids(&plan, |e| e.source == path.join("node_modules"));
        assert_eq!(selected.len(), 1, "{:?}", plan.warnings);
        assert!(plan
            .entries
            .iter()
            .all(|e| !e.source.starts_with(path.join(".venv"))));
        cat.confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {})
            .unwrap();
        assert!(!path.join("node_modules").exists());
        for name in [".env", ".venv/Lib/data.sqlite3"] {
            assert_eq!(fs::read_to_string(path.join(name)).unwrap(), "fixture");
        }
    }
}

#[test]
fn unity_package_cache_is_cleaned_as_one_folder() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("game");
    project(&path, false);
    fs::create_dir_all(path.join("ProjectSettings")).unwrap();
    fs::write(
        path.join("ProjectSettings/ProjectVersion.txt"),
        "m_EditorVersion: 6000.0.1f1\n",
    )
    .unwrap();
    fs::create_dir_all(path.join("Packages")).unwrap();
    fs::write(path.join("Packages/manifest.json"), "{\"dependencies\":{}}").unwrap();
    git(&path, &["add", "ProjectSettings", "Packages"]);
    git(&path, &["commit", "-qm", "unity"]);
    let cache = path.join("Library/PackageCache/com.example.tool@1.2.3");
    fs::create_dir_all(cache.join("Editor")).unwrap();
    fs::write(cache.join("package.json"), "{}").unwrap();
    fs::write(cache.join("Editor/.hidden"), "x").unwrap();
    // Library itself holds other Unity state; only the package cache goes.
    fs::write(path.join("Library/ArtifactDB"), "db").unwrap();
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    let chosen = ids(&plan, |e| e.source.ends_with("PackageCache"));
    assert_eq!(chosen.len(), 1, "{plan:?}");
    let receipt = cat
        .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
    assert!(!path.join("Library/PackageCache").exists());
    assert!(path.join("Library/ArtifactDB").exists());
}

#[test]
fn next_build_output_is_cleaned_as_one_folder() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("site");
    project(&path, false);
    fs::write(
        path.join("package.json"),
        "{\"dependencies\":{\"next\":\"15.0.0\"}}",
    )
    .unwrap();
    git(&path, &["add", "package.json"]);
    git(&path, &["commit", "-qm", "next"]);
    fs::create_dir_all(path.join(".next/cache/webpack")).unwrap();
    fs::write(path.join(".next/BUILD_ID"), "fixture").unwrap();
    fs::write(path.join(".next/cache/webpack/0.pack"), vec![0u8; 64]).unwrap();
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    let chosen = ids(&plan, |e| e.source.ends_with(".next"));
    assert_eq!(chosen.len(), 1, "{plan:?}");
    let receipt = cat
        .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
    assert!(!path.join(".next").exists());
    assert!(path.join("package.json").exists());
}

#[test]
fn pnpm_packages_and_a_second_next_build_are_cleaned_without_touching_link_targets() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("site");
    fs::create_dir_all(&path).unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    fs::write(
        path.join("package.json"),
        "{\"dependencies\":{\"next\":\"16.0.0\"}}",
    )
    .unwrap();
    fs::write(path.join(".gitignore"), "/node_modules\n/.next-*/\n").unwrap();
    git(&path, &["add", "-A"]);
    git(&path, &["commit", "-qm", "next"]);
    // pnpm's shared store, outside the project.
    let store = temp.path().join("store/demo");
    fs::create_dir_all(&store).unwrap();
    for i in 0..50 {
        fs::write(store.join(format!("f{i}.js")), "x").unwrap();
    }
    // pnpm layout: package files hard-linked from the store, the package
    // name a junction into .pnpm, and a junction straight to the store.
    let pkg = path.join("node_modules/.pnpm/demo@1.0.0/node_modules/demo");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(
        path.join("node_modules/.modules.yaml"),
        "layoutVersion: 5\n",
    )
    .unwrap();
    for i in 0..50 {
        fs::hard_link(store.join(format!("f{i}.js")), pkg.join(format!("f{i}.js"))).unwrap();
    }
    fs::write(pkg.join("only-here.js"), vec![0u8; 4096]).unwrap();
    let junction = |link: &Path, target: &Path| {
        let out = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link.to_str().unwrap().replace('/', "\\"))
            .arg(target.to_str().unwrap().replace('/', "\\"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?} {link:?}");
    };
    junction(&path.join("node_modules/demo"), &pkg);
    junction(&path.join("node_modules/store-link"), &store);
    // A build made with another distDir, with a Turbopack-style link.
    fs::create_dir_all(path.join(".next-prod/node_modules")).unwrap();
    fs::write(path.join(".next-prod/BUILD_ID"), "fixture").unwrap();
    junction(&path.join(".next-prod/node_modules/demo-1a2b"), &pkg);
    // A folder that only starts with .next- is not a build.
    fs::create_dir_all(path.join(".next-notes")).unwrap();
    fs::write(path.join(".next-notes/todo.txt"), "keep").unwrap();
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        for name in ["node_modules", ".next-prod"] {
            assert_eq!(
                ids(&plan, |e| e.source.ends_with(name)).len(),
                1,
                "{mode:?} {plan:?}"
            );
        }
        // Not a build: Clean leaves it out; Deep clean offers it only as an
        // ignored folder, not recommended.
        assert!(
            plan.entries
                .iter()
                .all(|e| !e.source.starts_with(path.join(".next-notes"))
                    || (mode == PreviewMode::Squeaky && !e.recommended)),
            "{plan:?}"
        );
    }
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    let chosen = ids(&plan, |e| {
        e.source.ends_with("node_modules") || e.source.ends_with(".next-prod")
    });
    let receipt = cat
        .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
        .unwrap();
    assert!(
        receipt.items.iter().all(|i| i.status == "deleted"),
        "{receipt:?}"
    );
    assert!(!path.join("node_modules").exists());
    assert!(!path.join(".next-prod").exists());
    assert!(path.join(".next-notes/todo.txt").exists());
    // Link targets outside the folder are untouched.
    for i in 0..50 {
        assert!(store.join(format!("f{i}.js")).exists());
    }
}

#[test]
fn deep_draft_shares_only_current_checkout_evidence_and_rechecks_at_confirmation() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("studio");
    project(&path, true);
    for i in 0..10 {
        let dir = path.join(format!("cache{i}"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("notes.tmp"), "sample").unwrap();
    }
    let rules = path.join(".gitignore");
    fs::write(&rules, "/node_modules/\n/.venv/\n/cache*/\n").unwrap();
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    let review = || {
        cat.cleanup_options(vec![id.clone()], PreviewMode::Squeaky)
            .unwrap()
    };
    let plan = review();
    assert_eq!(plan.entries.len(), 12);
    assert_eq!(
        ids(&plan, |e| e.directory && e.recycle && e.bytes == 6).len(),
        10
    );
    let caches = ids(&plan, |e| e.source.to_string_lossy().contains("cache"));
    let risky = ids(&plan, |e| {
        !e.recommended && e.source.to_string_lossy().contains("cache")
    });
    fs::write(&rules, "/node_modules/\n/.venv/\n/cache*/\n!/cache2/\n").unwrap();
    // PA-I72: the folder no longer ignored is reported on its own; the
    // other accepted folders go.
    let receipt = cat
        .confirm_cleanup(plan.operation_id, caches, risky, |_, _, _| {})
        .unwrap();
    for item in &receipt.items {
        let expected = item.entry.source.ends_with("cache2");
        assert_eq!(item.status == "blocked", expected, "{item:?}");
    }
    assert!(path.join("cache2/notes.tmp").exists() && !path.join("cache3").exists());
    assert!(path.join("node_modules/demo/index.js").exists());

    let plan = review();
    assert_eq!(plan.entries.len(), 2, "{plan:?}");
    assert!(!plan.entries.iter().any(|e| e.source.ends_with("cache2")));
    git(&path, &["add", "-f", "node_modules/demo/index.js"]);
    let selected = ids(&plan, |e| e.source.ends_with("node_modules"));
    let receipt = cat
        .confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "blocked", "{receipt:?}");
    assert!(path.join("node_modules/demo/index.js").exists());
    assert!(!review()
        .entries
        .iter()
        .any(|e| e.source.ends_with("node_modules")));
}

#[test]
fn ignored_database_families_stay_together() {
    let t = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = t.path().join("work");
    let path = root.join("app");
    project(&path, false);
    fs::create_dir(path.join("data")).unwrap();
    fs::write(path.join(".gitignore"), "/data/\n/node_modules/\n").unwrap();
    for ext in ["db", "sqlite", "sqlite3", "DB3"] {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            fs::write(path.join(format!("data/demo.{ext}{suffix}")), "fixture").unwrap();
        }
    }
    fs::write(path.join("data/scratch.tmp"), "other").unwrap();
    let cat = catalog(t.path(), &root);
    let (plan, _, _) = cat
        .cleanup_inventory(
            vec![identity(&path).unwrap()],
            PreviewMode::Squeaky,
            |_, _, _| {},
        )
        .unwrap();
    let offered = plan
        .entries
        .iter()
        .filter(|e| e.source.starts_with(path.join("data")))
        .map(|e| e.source.clone())
        .collect::<Vec<_>>();
    assert_eq!(offered, vec![path.join("data/scratch.tmp")]);
    assert!(plan.warnings.iter().any(|w| w.contains("database")));
    let selected = ids(&plan, |e| e.source.ends_with("scratch.tmp"));
    cat.confirm_cleanup(plan.operation_id, selected.clone(), selected, |_, _, _| {})
        .unwrap();
    assert_eq!(fs::read_dir(path.join("data")).unwrap().count(), 16);
}

/// A main checkout with linked worktrees elsewhere, including a stale
/// registration from another system, still offers its output. A worktree
/// registered inside the checkout keeps the whole checkout protected.
#[test]
fn worktrees_inside_a_checkout_are_kept_while_the_rest_is_cleaned() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    let outside = temp.path().join("elsewhere");
    git(
        &path,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            outside.to_str().unwrap(),
        ],
    );
    // A registration left behind by a container: its folder never existed here.
    let stale = path.join(".git/worktrees/agent-stale");
    fs::create_dir_all(&stale).unwrap();
    fs::write(
        stale.join("gitdir"),
        "/home/claude/app/.claude/worktrees/agent-stale/.git\n",
    )
    .unwrap();
    fs::write(stale.join("commondir"), "../..\n").unwrap();
    fs::write(stale.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        assert!(
            plan.entries
                .iter()
                .any(|e| e.source.ends_with("node_modules")),
            "{mode:?}: {:?}",
            plan.exclusions
        );
    }
    // Registered inside the checkout, in an ignored folder.
    fs::write(
        path.join(".gitignore"),
        "/node_modules/\n/.venv/\n/target/\n*.tmp\n/.claude/\n",
    )
    .unwrap();
    git(&path, &["add", ".gitignore"]);
    git(&path, &["commit", "-qm", "ignore agents"]);
    let nested = path.join(".claude/worktrees/agent");
    fs::create_dir_all(nested.parent().unwrap()).unwrap();
    git(
        &path,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent",
            nested.to_str().unwrap(),
        ],
    );
    fs::write(nested.join("work.txt"), "unsaved").unwrap();
    // PA-I72: the rest of the project is still offered; the worktree, an
    // ignored folder behind its own `.git` file, never is.
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan = cat
            .cleanup_options(vec![id.clone()], mode)
            .unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        assert!(
            plan.entries
                .iter()
                .any(|e| e.source.ends_with("node_modules")),
            "{mode:?}: {:?}",
            plan.exclusions
        );
        assert!(
            !plan
                .entries
                .iter()
                .any(|e| e.source.starts_with(path.join(".claude"))),
            "{mode:?}: {:?}",
            plan.entries
        );
    }
    let plan = cat
        .cleanup_options(vec![id.clone()], PreviewMode::Squeaky)
        .unwrap();
    let all = ids(&plan, |_| true);
    let risky = ids(&plan, |e| !e.recommended);
    cat.confirm_cleanup(plan.operation_id, all, risky, |_, _, _| {})
        .unwrap();
    assert!(nested.join("work.txt").exists() && nested.join(".git").is_file());
    assert!(!path.join("node_modules").exists());
    // Without its `.git` file the folder is no longer marked as a
    // worktree, so the whole project is refused again.
    fs::remove_file(nested.join(".git")).unwrap();
    fs::create_dir_all(path.join("node_modules/demo")).unwrap();
    fs::write(path.join("node_modules/demo/index.js"), "x").unwrap();
    let plan = cat
        .cleanup_options(vec![id.clone()], PreviewMode::Artifacts)
        .unwrap();
    assert!(plan.entries.is_empty(), "{:?}", plan.entries);
    assert!(
        plan.exclusions
            .iter()
            .any(|e| e.contains("registered inside this checkout")),
        "{:?}",
        plan.exclusions
    );
}

/// PA-I71: a tool rewriting its own generated folder between review and
/// confirmation (an editor's background build, a dev server) does not stop
/// the cleanup. The folder is still the same folder and still qualifies, so
/// it is removed as it is now. An ordinary ignored file that changed still
/// stops the run.
#[test]
fn a_generated_folder_rewritten_after_review_is_still_cleaned() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    fs::write(path.join("notes.tmp"), "scratch").unwrap();
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        fs::create_dir_all(path.join("node_modules/demo")).unwrap();
        fs::write(path.join("node_modules/demo/index.js"), "export default 1").unwrap();
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        let units = ids(&plan, |e| e.source.ends_with("node_modules"));
        assert_eq!(units.len(), 1, "{mode:?}");
        // The tool writes after the review opened.
        fs::write(path.join("node_modules/demo/index.js"), "export default 22").unwrap();
        fs::write(
            path.join("node_modules/demo/added.js"),
            "export const x = 1",
        )
        .unwrap();
        fs::create_dir_all(path.join("node_modules/.cache/tool")).unwrap();
        fs::write(path.join("node_modules/.cache/tool/state.bin"), [7u8; 64]).unwrap();
        let receipt = cat
            .confirm_cleanup(plan.operation_id, units, vec![], |_, _, _| {})
            .unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        assert_eq!(receipt.items.len(), 1, "{mode:?}");
        assert_eq!(receipt.items[0].status, "deleted", "{mode:?}: {receipt:?}");
        assert!(!path.join("node_modules").exists(), "{mode:?}");
        assert!(path.join("package.json").exists());
    }
    // An ignored scratch file that changed after review is not removed.
    let plan = cat
        .cleanup_options(vec![id.clone()], PreviewMode::Squeaky)
        .unwrap();
    let notes = ids(&plan, |e| e.source.ends_with("notes.tmp"));
    fs::write(path.join("notes.tmp"), "edited after review").unwrap();
    let risky = notes.clone();
    let result = cat.confirm_cleanup(plan.operation_id, notes, risky, |_, _, _| {});
    match result {
        Err(e) => assert!(e.starts_with(CHANGED), "{e}"),
        Ok(receipt) => assert!(
            receipt.items.iter().all(|i| i.status != "recycled"),
            "{receipt:?}"
        ),
    }
    assert_eq!(
        fs::read_to_string(path.join("notes.tmp")).unwrap(),
        "edited after review"
    );
}

fn offers_node_modules(
    cat: &Catalog,
    path: &Path,
    mode: PreviewMode,
) -> Result<CleanupOptions, String> {
    let plan = cat
        .cleanup_options(vec![identity(path).unwrap()], mode)
        .map_err(|e| e.to_string())?;
    if plan
        .entries
        .iter()
        .any(|e| e.source.ends_with("node_modules"))
    {
        Ok(plan)
    } else {
        Err(format!("{:?}", plan.exclusions))
    }
}

fn age(path: &Path, seconds: u64) {
    let when = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

/// PA-I72: a repository with its own `.git` folder inside another one is
/// cleaned on its own, unless the outer repository tracks files in it.
#[test]
fn nested_checkout_is_cleaned_unless_the_outer_repository_tracks_it() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let outer = root.join("sandbox");
    project(&outer, false);
    let inner = outer.join("demo");
    project(&inner, false);
    // A second pair where the outer repository committed the inner files
    // before the inner repository was created.
    let shared = root.join("shared");
    project(&shared, false);
    let claimed = shared.join("demo");
    fs::create_dir_all(&claimed).unwrap();
    fs::write(claimed.join("package.json"), r#"{"name":"demo"}"#).unwrap();
    git(&shared, &["add", "demo/package.json"]);
    git(&shared, &["commit", "-qm", "claim demo"]);
    fs::remove_file(claimed.join("package.json")).unwrap();
    project(&claimed, false);
    let cat = catalog(temp.path(), &root);
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        // The outer repository keeps the inner one out of its own review.
        assert!(offers_node_modules(&cat, &outer, mode)
            .unwrap()
            .entries
            .iter()
            .all(|e| !e.source.starts_with(&inner)));
        let err = offers_node_modules(&cat, &claimed, mode).unwrap_err();
        // Discovery may already leave it out; the engine refuses it either way.
        assert!(
            err.contains("outer repository tracks") || err.contains("Project unavailable"),
            "{mode:?}: {err}"
        );
        let plan =
            offers_node_modules(&cat, &inner, mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        let units = ids(&plan, |e| e.source.ends_with("node_modules"));
        let receipt = cat
            .confirm_cleanup(plan.operation_id, units, vec![], |_, _, _| {})
            .unwrap();
        assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
        assert!(!inner.join("node_modules").exists());
        assert!(inner.join("package.json").exists());
        assert!(outer.join("node_modules").exists());
        project_modules(&inner);
    }
    assert!(claimed.join("node_modules").exists());
}

fn project_modules(path: &Path) {
    fs::create_dir_all(path.join("node_modules/demo")).unwrap();
    fs::write(path.join("node_modules/.package-lock.json"),r#"{"name":"studio","requires":true,"lockfileVersion":3,"packages":{"node_modules/demo":{"version":"1.0.0"}}}"#).unwrap();
    fs::write(
        path.join("node_modules/demo/package.json"),
        r#"{"name":"demo","version":"1.0.0","main":"index.js"}"#,
    )
    .unwrap();
    fs::write(path.join("node_modules/demo/index.js"), "export default 1").unwrap();
}

/// PA-I72: what a crashed Git or an empty fetch leaves in `.git` does not
/// stop cleanup. A lock that Git may still hold does.
#[test]
fn stale_git_leftovers_do_not_block_cleanup() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let locked = root.join("locked");
    project(&locked, false);
    // Never committed: `git init` and a fetch that found nothing.
    let unborn = root.join("unborn");
    fs::create_dir_all(&unborn).unwrap();
    fs::write(
        unborn.join("package.json"),
        r#"{"name":"studio","dependencies":{"demo":"1.0.0"}}"#,
    )
    .unwrap();
    fs::write(unborn.join(".gitignore"), "/node_modules/\n").unwrap();
    project_modules(&unborn);
    git(&unborn, &["init", "-q", "-b", "main"]);
    fs::write(unborn.join(".git/FETCH_HEAD"), "").unwrap();
    // Never committed, with a file staged twice: the first blob is left over.
    let staged = root.join("staged");
    fs::create_dir_all(&staged).unwrap();
    fs::write(staged.join(".gitignore"), "/node_modules/\n").unwrap();
    project_modules(&staged);
    git(&staged, &["init", "-q", "-b", "main"]);
    fs::write(staged.join("package.json"), r#"{"name":"draft"}"#).unwrap();
    git(&staged, &["add", "package.json", ".gitignore"]);
    fs::write(
        staged.join("package.json"),
        r#"{"name":"studio","dependencies":{"demo":"1.0.0"}}"#,
    )
    .unwrap();
    git(&staged, &["add", "package.json"]);
    // Never committed on a branch, but a tool saved a snapshot commit.
    let snapshot = root.join("snapshot");
    fs::create_dir_all(&snapshot).unwrap();
    fs::write(snapshot.join(".gitignore"), "/node_modules/\n").unwrap();
    fs::write(
        snapshot.join("package.json"),
        r#"{"name":"studio","dependencies":{"demo":"1.0.0"}}"#,
    )
    .unwrap();
    project_modules(&snapshot);
    git(&snapshot, &["init", "-q", "-b", "main"]);
    git(&snapshot, &["add", "package.json", ".gitignore"]);
    git(&snapshot, &["commit", "-qm", "snapshot"]);
    git(&snapshot, &["update-ref", "-d", "refs/heads/main"]);
    git(&snapshot, &["add", "package.json", ".gitignore"]);
    let cat = catalog(temp.path(), &root);
    let lock = locked.join(".git/index.lock");
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        offers_node_modules(&cat, &unborn, mode).unwrap_or_else(|e| panic!("unborn {mode:?}: {e}"));
        offers_node_modules(&cat, &staged, mode).unwrap_or_else(|e| panic!("staged {mode:?}: {e}"));
        assert!(
            offers_node_modules(&cat, &snapshot, mode).is_err(),
            "{mode:?}: snapshot"
        );
        fs::write(&lock, "").unwrap();
        assert!(
            offers_node_modules(&cat, &locked, mode).is_err(),
            "{mode:?}: fresh lock"
        );
        age(&lock, 2 * 3600);
        let plan = offers_node_modules(&cat, &locked, mode)
            .unwrap_or_else(|e| panic!("stale {mode:?}: {e}"));
        if mode == PreviewMode::Artifacts {
            let units = ids(&plan, |e| e.source.ends_with("node_modules"));
            let receipt = cat
                .confirm_cleanup(plan.operation_id, units, vec![], |_, _, _| {})
                .unwrap();
            assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
            assert!(lock.exists(), "the lock is the owner's to remove");
            project_modules(&locked);
        }
        fs::remove_file(&lock).unwrap();
    }
    // FETCH_HEAD with fetched commits is history the review cannot see.
    fs::write(
        unborn.join(".git/FETCH_HEAD"),
        "0123456789abcdef0123456789abcdef01234567\t\tbranch 'main'\n",
    )
    .unwrap();
    assert!(offers_node_modules(&cat, &unborn, PreviewMode::Artifacts).is_err());
}

/// PA-I72: installed packages ship certificates and databases (certifi's
/// `cacert.pem`). They do not keep a Python environment; a personal file
/// outside the installed packages still does.
#[test]
fn packaged_certificates_do_not_keep_a_python_environment() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("analysis");
    project(&path, true);
    for name in [
        ".venv/Lib/site-packages/certifi/cacert.pem",
        ".venv/Lib/site-packages/pkg/fixtures/sample.db",
        ".venv/lib/python3.12/site-packages/pkg/schema.sql",
    ] {
        fs::create_dir_all(path.join(name).parent().unwrap()).unwrap();
        fs::write(path.join(name), "fixture").unwrap();
    }
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        assert_eq!(
            ids(&plan, |e| e.source.ends_with(".venv")).len(),
            1,
            "{mode:?}: {:?}",
            plan.exclusions
        );
    }
    fs::write(path.join(".venv/secrets.json"), "{}").unwrap();
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        assert!(
            ids(&plan, |e| e.source.ends_with(".venv")).is_empty(),
            "{mode:?}"
        );
    }
    assert!(path.join(".venv/secrets.json").exists());
}

/// PA-I72: Deep clean of a project with more ignored files than one review
/// can list still offers what Clean offers, and says why it offers no more.
#[test]
fn deep_clean_beyond_the_listing_limit_still_offers_build_output() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    let scratch = path.join("renders");
    fs::create_dir_all(&scratch).unwrap();
    for n in 0..5_200 {
        fs::write(scratch.join(format!("frame-{n:05}.tmp")), "x").unwrap();
    }
    let cat = catalog(temp.path(), &root);
    let plan = offers_node_modules(&cat, &path, PreviewMode::Squeaky).unwrap();
    assert!(
        plan.exclusions
            .iter()
            .any(|e| e.contains("More ignored files than one review")),
        "{:?}",
        plan.exclusions
    );
    assert!(plan.entries.iter().all(|e| !e.source.starts_with(&scratch)));
    let units = ids(&plan, |e| e.source.ends_with("node_modules"));
    let receipt = cat
        .confirm_cleanup(plan.operation_id, units, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
    assert!(scratch.join("frame-00000.tmp").exists());
}

/// PA-I72: test and lint caches that their tool marked as caches (a
/// `CACHEDIR.TAG`, or the tool's own `.gitignore` of `*`) are deleted as one
/// folder, even when they hold a database file. A user's folder that only
/// ignores itself stays.
#[test]
fn tool_marked_caches_are_cleaned_as_one_folder() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("lab");
    project(&path, false);
    let tag =
        "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag.\n";
    for (name, body) in [
        (
            ".pytest_cache/.gitignore",
            "# Created by pytest automatically.\n*\n",
        ),
        (".pytest_cache/CACHEDIR.TAG", tag),
        (".pytest_cache/v/cache/nodeids", "[]"),
        (
            ".mypy_cache/.gitignore",
            "# Automatically created by mypy\n*\n",
        ),
        (".mypy_cache/CACHEDIR.TAG", tag),
        (".mypy_cache/3.12/cache.db", "sqlite"),
        (
            ".ruff_cache/.gitignore",
            "# Automatically created by ruff.\n*\n",
        ),
        (".ruff_cache/0.16.8/123", "cache"),
        ("localdata/.gitignore", "*\n"),
        ("localdata/notes.db", "mine"),
    ] {
        fs::create_dir_all(path.join(name).parent().unwrap()).unwrap();
        fs::write(path.join(name), body).unwrap();
    }
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        let caches = ids(&plan, |e| {
            e.directory
                && e.source
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().ends_with("_cache"))
        });
        assert_eq!(caches.len(), 3, "{mode:?}: {:?}", plan.exclusions);
        assert!(plan
            .entries
            .iter()
            .all(|e| !e.source.starts_with(path.join("localdata"))));
        if mode == PreviewMode::Squeaky {
            let receipt = cat
                .confirm_cleanup(plan.operation_id, caches, vec![], |_, _, _| {})
                .unwrap();
            assert!(
                receipt.items.iter().all(|i| i.status == "deleted"),
                "{receipt:?}"
            );
            for name in [".pytest_cache", ".mypy_cache", ".ruff_cache"] {
                assert!(!path.join(name).exists(), "{name}");
            }
        }
    }
    assert_eq!(
        fs::read_to_string(path.join("localdata/notes.db")).unwrap(),
        "mine"
    );
}

/// PA-I72: a shallow clone and a checkout with submodules are cleaned. The
/// submodule's own working tree is a nested repository and stays.
#[test]
fn shallow_clones_and_checkouts_with_submodules_are_cleaned() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let origin = temp.path().join("origin");
    project(&origin, false);
    fs::write(origin.join("README.md"), "two").unwrap();
    git(&origin, &["add", "README.md"]);
    git(&origin, &["commit", "-qm", "second"]);
    let url = format!(
        "file:///{}",
        origin.display().to_string().replace('\\', "/")
    );
    fs::create_dir_all(&root).unwrap();
    git(&root, &["clone", "-q", "--depth", "1", &url, "shallow"]);
    let shallow = root.join("shallow");
    assert!(shallow.join(".git/shallow").exists());
    project_modules(&shallow);
    let host = root.join("host");
    project(&host, false);
    git(
        &host,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &url,
            "lib/dep",
        ],
    );
    // A tracked symbolic link, as a checkout without symlink support keeps it.
    fs::write(host.join("latest"), "README.md").unwrap();
    let blob = Command::new("git")
        .current_dir(&host)
        .args(["hash-object", "-w", "latest"])
        .output()
        .unwrap();
    let blob = String::from_utf8(blob.stdout).unwrap();
    git(
        &host,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{},latest", blob.trim()),
        ],
    );
    git(&host, &["commit", "-qm", "submodule and link"]);
    assert!(host.join(".git/modules").is_dir());
    project_modules(&host.join("lib/dep"));
    let cat = catalog(temp.path(), &root);
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        offers_node_modules(&cat, &shallow, mode)
            .unwrap_or_else(|e| panic!("shallow {mode:?}: {e}"));
        let plan =
            offers_node_modules(&cat, &host, mode).unwrap_or_else(|e| panic!("host {mode:?}: {e}"));
        assert!(
            plan.entries
                .iter()
                .all(|e| !e.source.starts_with(host.join("lib/dep"))),
            "{mode:?}: {:?}",
            plan.entries
        );
        if mode == PreviewMode::Squeaky {
            let units = ids(&plan, |e| e.source == host.join("node_modules"));
            let receipt = cat
                .confirm_cleanup(plan.operation_id, units, vec![], |_, _, _| {})
                .unwrap();
            assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
        }
    }
    assert!(host.join("lib/dep/node_modules/demo/index.js").exists());
    assert!(host.join("lib/dep/README.md").exists());
    assert!(host.join("latest").exists());
}

/// PA-I72: every item a Deep clean review lists can be confirmed together,
/// even past 4,096 items.
#[test]
fn a_deep_clean_with_thousands_of_items_can_be_confirmed_whole() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    let scratch = path.join("renders");
    fs::create_dir_all(&scratch).unwrap();
    for n in 0..4_200 {
        fs::write(scratch.join(format!("frame-{n:05}.tmp")), "x").unwrap();
    }
    let cat = catalog(temp.path(), &root);
    let plan = cat
        .cleanup_options(vec![identity(&path).unwrap()], PreviewMode::Squeaky)
        .unwrap();
    assert!(plan.entries.len() > 4_096, "{}", plan.entries.len());
    let all = ids(&plan, |_| true);
    cat.review_cleanup(plan.operation_id, all).unwrap();
}

/// PA-I72: names that mean a user's cache elsewhere (`.yarn`, `vendor`,
/// `.gradle`) are package or project contents inside a project. A `target`
/// without Cargo.toml is an ordinary ignored folder, not a blocker.
#[test]
fn package_contents_and_lookalike_names_do_not_block() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    for file in [
        "node_modules/.pnpm/web@1.0.0/node_modules/web/.yarn/install-state.gz",
        "node_modules/demo/vendor/lib.js",
        "android/.gradle/8.0/checksums.bin",
        "tools/target/output.bin",
    ] {
        let p = path.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }
    fs::write(
        path.join(".gitignore"),
        "/node_modules/\n.gradle/\ntarget/\n",
    )
    .unwrap();
    git(&path, &["add", ".gitignore"]);
    git(&path, &["commit", "-qm", "ignore"]);
    let cat = catalog(temp.path(), &root);
    offers_node_modules(&cat, &path, PreviewMode::Artifacts).unwrap();
    let deep = offers_node_modules(&cat, &path, PreviewMode::Squeaky).unwrap();
    for folder in ["android/.gradle", "tools/target"] {
        assert!(
            deep.entries.iter().any(|e| e.source == path.join(folder)),
            "{folder}: {:?} {:?}",
            deep.entries,
            deep.exclusions
        );
    }
}

/// PA-I72: a folder with more entries than one review can hold (a tool's
/// downloaded data) is left in place, and the rest of the project is still
/// offered instead of the whole project being refused.
#[test]
fn a_folder_too_large_to_list_does_not_hide_the_rest() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    let data = path.join("tools/data/cores");
    fs::create_dir_all(&data).unwrap();
    for n in 0..100_100 {
        fs::File::create(data.join(format!("{n}.h"))).unwrap();
    }
    fs::write(path.join("tools/notes.txt"), "keep").unwrap();
    let cat = catalog(temp.path(), &root);
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan =
            offers_node_modules(&cat, &path, mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        assert!(
            !plan
                .entries
                .iter()
                .any(|e| e.source.starts_with(path.join("tools"))),
            "{mode:?}"
        );
    }
    assert!(data.join("0.h").exists() && path.join("tools/notes.txt").exists());
}

/// PA-I72: after confirmation each item stands on its own evidence. Work
/// elsewhere in the project during the run (an agent writing notes, a
/// commit, an editor refreshing Git) stops nothing; a reviewed file that
/// changed stops only itself, and the rest of the project still goes.
#[test]
fn activity_during_a_run_stops_only_the_item_that_changed() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, false);
    fs::create_dir_all(path.join("outputs")).unwrap();
    for n in ["a.md", "b.md", "c.md"] {
        fs::write(path.join("outputs").join(n), n).unwrap();
    }
    fs::write(path.join(".gitignore"), "/node_modules/\noutputs/\n").unwrap();
    fs::write(path.join("src.txt"), "v1").unwrap();
    git(&path, &["add", "."]);
    git(&path, &["commit", "-qm", "base"]);
    let cat = catalog(temp.path(), &root);
    let plan = cat
        .cleanup_options(vec![identity(&path).unwrap()], PreviewMode::Squeaky)
        .unwrap();
    let all = ids(&plan, |_| true);
    let risky = ids(&plan, |e| !e.recommended);
    let first = plan.entries[0].source.clone();
    let changed = path.join("outputs/b.md");
    let receipt = cat
        .confirm_cleanup(plan.operation_id, all, risky, |n, _, _| {
            if n != 1 {
                return;
            }
            fs::write(path.join("notes-from-agent.md"), "new").unwrap();
            fs::write(path.join("src.txt"), "v2").unwrap();
            git(&path, &["commit", "-qam", "work"]);
            if !changed.starts_with(&first) {
                fs::write(&changed, "edited after review").unwrap();
            }
        })
        .unwrap();
    for item in &receipt.items {
        let expected = if changed.starts_with(&item.entry.source) && !changed.starts_with(&first) {
            "blocked"
        } else if item.entry.recycle {
            "recycled"
        } else {
            "deleted"
        };
        assert!(
            item.status == expected || (expected == "recycled" && item.status == "deleted"),
            "{item:?}"
        );
    }
    assert!(!path.join("node_modules").exists());
    assert!(path.join("notes-from-agent.md").exists());
    assert_eq!(fs::read_to_string(&changed).unwrap(), "edited after review");
}

/// PA-I72, the owner's model: the dialog shows the saved list at once;
/// accepting deletes each item, counts one already gone as done, and the
/// project's saved list is measured again afterwards.
#[test]
fn saved_list_is_shown_at_once_and_refreshed_after_cleaning() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("app");
    project(&path, true);
    let cat = catalog(temp.path(), &root);
    let id = identity(&path).unwrap();
    cat.warm_cleanup(vec![id.clone()], PreviewMode::Artifacts)
        .unwrap();
    // Removed by hand after the list was saved.
    fs::rename(path.join("node_modules"), temp.path().join("by-hand")).unwrap();
    let (plan, _, hits) = cat
        .cleanup_inventory(vec![id.clone()], PreviewMode::Artifacts, |_, _, _| {})
        .unwrap();
    assert_eq!(hits, 1);
    assert_eq!(plan.entries.len(), 2, "{plan:?}");
    let all = ids(&plan, |_| true);
    let receipt = cat
        .confirm_cleanup(plan.operation_id, all, vec![], |_, _, _| {})
        .unwrap();
    let status = |name: &str| {
        receipt
            .items
            .iter()
            .find(|i| i.entry.source.ends_with(name))
            .map(|i| i.status.clone())
            .unwrap()
    };
    assert_eq!(status("node_modules"), "already_absent");
    assert_eq!(status(".venv"), "deleted");
    assert!(!path.join(".venv").exists());
    cat.remeasure_cleanup(vec![id.clone()], PreviewMode::Artifacts)
        .unwrap();
    let (after, _, _) = cat
        .cleanup_inventory(vec![id], PreviewMode::Artifacts, |_, _, _| {})
        .unwrap();
    assert!(after.entries.is_empty(), "{after:?}");
}

/// PA-I72: linked worktrees, submodules and folders without Git are
/// cleaned like any checkout. Without Git, Deep clean offers what Clean
/// does: there is no record of which files are source.
#[test]
fn worktrees_submodules_and_plain_folders_are_cleaned() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let main = root.join("main");
    project(&main, false);
    let worktree = root.join("feature");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            worktree.to_str().unwrap(),
        ],
    );
    project_files(&worktree);
    let outer = root.join("outer");
    fs::create_dir_all(&outer).unwrap();
    fs::write(outer.join("readme.md"), "Outer").unwrap();
    git(&outer, &["init", "-q", "-b", "main"]);
    git(
        &outer,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            main.to_str().unwrap(),
            "lib",
        ],
    );
    git(&outer, &["add", "readme.md"]);
    git(&outer, &["commit", "-qm", "outer"]);
    let submodule = outer.join("lib");
    project_files(&submodule);
    let plain = root.join("plain");
    fs::create_dir_all(&plain).unwrap();
    project_files(&plain);
    fs::write(plain.join("notes.txt"), "mine").unwrap();
    fs::write(plain.join("local.tmp"), "mine").unwrap();
    let cat = catalog(temp.path(), &root);
    cat.add_project(plain.clone()).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    for (path, kind) in [
        (&worktree, DiscoveryKind::Worktree),
        (&submodule, DiscoveryKind::Submodule),
        (&plain, DiscoveryKind::Folder),
    ] {
        let id = identity(path).unwrap();
        let listed = cat.detail(&id).map(|d| d.project.candidate.kind);
        assert_eq!(listed, Ok(kind), "{path:?}");
        for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
            let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
            let offered = plan
                .entries
                .iter()
                .map(|e| e.source.strip_prefix(path).unwrap().to_owned())
                .collect::<Vec<_>>();
            assert_eq!(
                offered,
                [Path::new("node_modules")],
                "{kind:?} {mode:?} {plan:?}"
            );
        }
        let plan = cat
            .cleanup_options(vec![id], PreviewMode::Artifacts)
            .unwrap();
        let receipt = cat
            .confirm_cleanup(
                plan.operation_id.clone(),
                ids(&plan, |_| true),
                vec![],
                |_, _, _| {},
            )
            .unwrap();
        assert_eq!(receipt.items[0].status, "deleted", "{kind:?} {receipt:?}");
        assert!(!path.join("node_modules").exists());
        assert!(path.join("package.json").is_file());
    }
    assert!(plain.join("notes.txt").is_file() && plain.join("local.tmp").is_file());
    assert!(main.join("package.json").is_file());
}

/// npm output beside its manifest, nothing committed.
fn project_files(path: &Path) {
    fs::create_dir_all(path.join("node_modules/demo")).unwrap();
    if !path.join("package.json").exists() {
        fs::write(path.join("package.json"), r#"{"name":"studio"}"#).unwrap();
    }
    fs::write(
        path.join("node_modules/demo/package.json"),
        r#"{"name":"demo","version":"1.0.0"}"#,
    )
    .unwrap();
    fs::write(path.join("node_modules/demo/index.js"), "export default 1").unwrap();
}

/// R6.36: a confirmed cleanup is accepted at once and runs later, so the
/// next project's review can open while it waits.
#[test]
fn an_accepted_cleanup_waits_while_the_next_review_opens() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let (first, second) = (root.join("first"), root.join("second"));
    project(&first, false);
    project(&second, false);
    let cat = catalog(temp.path(), &root);
    let first_id = identity(&first).unwrap();
    let plan = cat
        .cleanup_options(vec![first_id.clone()], PreviewMode::Artifacts)
        .unwrap();
    let chosen = ids(&plan, |_| true);
    let accepted = cat
        .accept_cleanup(plan.operation_id, chosen, vec![])
        .unwrap();
    assert_eq!(accepted.projects()[0].0, first_id);
    assert!(accepted.items() > 0);
    // Nothing is deleted on acceptance.
    assert!(first.join("node_modules").exists());
    let next = cat
        .cleanup_options(vec![identity(&second).unwrap()], PreviewMode::Artifacts)
        .unwrap();
    assert!(!next.entries.is_empty());
    let receipt = cat.run_cleanup(accepted, |_, _, _| {}).unwrap();
    assert!(
        receipt.items.iter().all(|i| i.status == "deleted"),
        "{receipt:?}"
    );
    assert!(!first.join("node_modules").exists());
    assert!(second.join("node_modules").exists());
}

/// R6.35: read-only files inside a disposable folder do not stop it.
#[test]
fn read_only_files_inside_a_disposable_folder_are_deleted_with_it() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("studio");
    project(&path, false);
    let file = path.join("node_modules/demo/index.js");
    let mut perms = fs::metadata(&file).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&file, perms).unwrap();
    let cat = catalog(temp.path(), &root);
    let plan = cat
        .cleanup_options(vec![identity(&path).unwrap()], PreviewMode::Artifacts)
        .unwrap();
    let chosen = ids(&plan, |e| e.source.ends_with("node_modules"));
    assert_eq!(chosen.len(), 1, "{plan:?}");
    let receipt = cat
        .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
        .unwrap();
    assert_eq!(receipt.items[0].status, "deleted", "{receipt:?}");
    assert!(!path.join("node_modules").exists());
}

/// PA-I77: background checks wait while a review the user started runs,
/// and go on as soon as it ends.
#[test]
fn background_checks_wait_for_work_the_user_started() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let cat = Catalog::at(temp.path().join("state")).unwrap();
    let start = std::time::Instant::now();
    cat.yield_to_foreground();
    assert!(start.elapsed() < std::time::Duration::from_millis(50));
    let review = cat.foreground();
    let background = cat.clone();
    let waited = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        background.yield_to_foreground();
        start.elapsed()
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    drop(review);
    let waited = waited.join().unwrap();
    assert!(
        waited >= std::time::Duration::from_millis(250),
        "{waited:?}"
    );
    assert!(waited < std::time::Duration::from_secs(5), "{waited:?}");
}

// R6.35: metadata-only pinning must not drop the original alternate-stream
// refusal, and must leave the entire disposable folder unchanged.
#[test]
fn disposable_folder_with_named_stream_is_not_deleted() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let path = root.join("studio");
    project(&path, false);
    let stream = path.join("node_modules/demo/index.js:private");
    fs::write(&stream, "private work").unwrap();
    let cat = catalog(temp.path(), &root);
    let plan = cat
        .cleanup_options(vec![identity(&path).unwrap()], PreviewMode::Artifacts)
        .unwrap();
    let chosen = ids(&plan, |e| e.source.ends_with("node_modules"));
    if !chosen.is_empty() {
        let receipt = cat
            .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
            .unwrap();
        assert!(
            receipt.items.iter().all(|i| i.status != "deleted"),
            "{receipt:?}"
        );
    }
    assert_eq!(fs::read_to_string(&stream).unwrap(), "private work");
    assert!(path.join("node_modules/demo/package.json").is_file());
}
