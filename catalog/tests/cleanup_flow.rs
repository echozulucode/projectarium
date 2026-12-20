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

    // Changed: nothing is deleted and the caller is told to look again.
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    let modules = ids(&plan, |e| e.source.ends_with("node_modules"));
    cat.expire_cleanup_review();
    fs::write(
        path.join("node_modules/demo/index.js"),
        "export default 'a different and longer build'",
    )
    .unwrap();
    let error = cat
        .confirm_cleanup(plan.operation_id, modules, vec![], |_, _, _| {})
        .unwrap_err();
    assert!(error.starts_with(CHANGED), "{error}");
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
    let all = ids(&plan, |_| true);
    let risky = ids(&plan, |e| !e.recommended);
    fs::write(&rules, "/node_modules/\n/.venv/\n/cache*/\n!/cache2/\n").unwrap();
    let error = cat
        .confirm_cleanup(plan.operation_id, all, risky, |_, _, _| {})
        .unwrap_err();
    assert!(error.starts_with(CHANGED), "{error}");
    assert!(path.join("cache2/notes.tmp").exists());
    assert!(path.join("node_modules/demo/index.js").exists());

    let plan = review();
    assert_eq!(plan.entries.len(), 11);
    assert!(!plan.entries.iter().any(|e| e.source.ends_with("cache2")));
    git(&path, &["add", "-f", "node_modules/demo/index.js"]);
    let selected = ids(&plan, |e| e.source.ends_with("node_modules"));
    let error = cat
        .confirm_cleanup(plan.operation_id, selected, vec![], |_, _, _| {})
        .unwrap_err();
    assert!(error.starts_with(CHANGED), "{error}");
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
