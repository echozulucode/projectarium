use discovery::scan;
use model::*;
use std::{fs, path::Path, process::Command, sync::atomic::AtomicBool};

fn git(p: &Path, args: &[&str]) {
    git_at(p, args, 1_600_000_000)
}
fn git_at(p: &Path, args: &[&str], timestamp: i64) {
    let mut git = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            git.env_remove(key);
        }
    }
    let status = git
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", format!("{timestamp} +0000"))
        .env("GIT_COMMITTER_DATE", format!("{timestamp} +0000"))
        .env("GIT_ALLOW_PROTOCOL", "")
        .current_dir(p)
        .args([
            "-c",
            "user.email=local@example.invalid",
            "-c",
            "user.name=Fixture",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success());
}
fn repo(p: &Path) {
    fs::create_dir_all(p).unwrap();
    git(p, &["init", "-q"]);
    git(p, &["commit", "-q", "--allow-empty", "-m", "seed"]);
}
fn read(p: &Path, nested: bool, folders: bool) -> Vec<Candidate> {
    let r = Root {
        id: "r".into(),
        path: p.into(),
        nested,
        single: false,
        folders,
    };
    let result = scan(&r, &[], &AtomicBool::new(false), &|_| {});
    assert_eq!(
        result.event.outcome,
        ScanOutcome::Complete,
        "{:?}",
        result.event
    );
    result.projects
}

#[test]
fn opt_in_folder_conventions_are_shallow_and_revalidated() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path();
    for (name, files) in [
        ("model", &[".project", ".classpath"][..]),
        ("script", &["convert.py", "requirements.txt"]),
        ("tool", &["main.py", "test.py", "notes.md"]),
        ("crate", &["Cargo.toml"]),
        ("art", &["image.png", "notes.md"]),
        ("scratch", &["once.py"]),
        ("data", &["requirements.txt"]),
        ("vendor/ignored", &["package.json"]),
        ("parent/deep", &["go.mod"]),
    ] {
        let path = root.join(name);
        fs::create_dir_all(&path).unwrap();
        for file in files {
            fs::write(path.join(file), "").unwrap();
        }
    }
    assert!(read(root, false, false).is_empty());
    let found = read(root, false, true);
    assert_eq!(found.len(), 4);
    for c in &found {
        assert_eq!(c.kind, DiscoveryKind::Folder);
        discovery::revalidate(c).unwrap();
    }
    let script = found.iter().find(|c| c.path.ends_with("script")).unwrap();
    fs::remove_file(script.path.join("requirements.txt")).unwrap();
    assert!(discovery::revalidate(script).is_err());
}

#[test]
fn nested_and_worktree() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let p = tmp.path().join("Café & test");
    repo(&p);
    git(&p, &["worktree", "add", "-q", "--detach", "../linked"]);
    fs::write(p.join(".gitignore"), "refs/\n").unwrap();
    let ignored = p.join("refs").join("hidden");
    repo(&ignored);
    repo(&p.join("inner"));
    assert!(read(&ignored, true, true).is_empty());
    let cards = read(tmp.path(), false, true);
    assert_eq!(cards.len(), 2);
    assert_ne!(cards[0].id, cards[1].id);
    assert_eq!(cards[0].group, cards[1].group);
    assert!(cards.iter().all(|c| c.commit.is_some()));
    assert_eq!(cards[1].kind, DiscoveryKind::Worktree);
    let cards = read(tmp.path(), true, true);
    assert_eq!(cards.len(), 3);
    assert_eq!(cards[1].kind, DiscoveryKind::Nested);
    assert_eq!(cards[1].parent.as_ref(), Some(&cards[0].id));
}
#[test]
fn folders_opt_in() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    for child in ["docs", "sample", "vendor", "target", "node_modules"] {
        let p = tmp.path().join(child);
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("README.md"), "# Item").unwrap();
    }
    assert!(read(tmp.path(), false, false).is_empty());
    assert_eq!(read(tmp.path(), false, true).len(), 1);
}
#[test]
fn registered_and_bare() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let p = tmp.path().join("main");
    repo(&p);
    let sub = p.join("module");
    repo(&sub);
    git(&p, &["add", "module"]);
    fs::write(
        p.join(".gitmodules"),
        "[submodule \"module\"]\npath = module\n",
    )
    .unwrap();
    git(tmp.path(), &["init", "-q", "--bare", "other.git"]);
    let cards = read(tmp.path(), false, false);
    assert_eq!(cards.len(), 3);
    assert_eq!(cards[1].kind, DiscoveryKind::Submodule);
    assert_eq!(cards[2].kind, DiscoveryKind::Bare);
}
#[test]
fn uncertain_marker_is_left_out_and_cancel_is_incomplete() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = Root {
        id: "r".into(),
        path: tmp.path().into(),
        folders: true,
        nested: true,
        single: false,
    };
    fs::write(tmp.path().join(".git"), "malformed").unwrap();
    fs::write(tmp.path().join("README.md"), "Unsafe").unwrap();
    let batch = scan(&root, &[], &AtomicBool::new(false), &|_| {});
    // Left out and counted, not a partial pass.
    assert_eq!(batch.event.outcome, ScanOutcome::Complete);
    assert_eq!(batch.event.counters.skipped, 1);
    assert!(batch.projects.is_empty());
    let batch = scan(&root, &[], &AtomicBool::new(true), &|_| {});
    assert_eq!(batch.event.outcome, ScanOutcome::Canceled);
}

#[cfg(windows)]
#[test]
fn junction_does_not_import_external_project() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = tmp.path().join("root");
    let external = tmp.path().join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&external).unwrap();
    fs::write(external.join("README.md"), "outside").unwrap();
    let status=Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path 'root/link' -Target (Resolve-Path 'outside').Path -ErrorAction Stop | Out-Null"]).current_dir(tmp.path()).status().unwrap();
    assert!(status.success());
    assert!(read(&root, true, true).is_empty());
    assert!(external.join("README.md").is_file());
    let mut linked = single(&external);
    linked.path = root.join("link");
    rejected(&linked);
}

#[test]
fn explicit_vendor_descendant_still_suppresses_folder_fallback() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let base = tmp.path().join("vendor").join("notes");
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("README.md"), "Dependency").unwrap();
    assert!(read(&base, true, true).is_empty());
}

#[test]
fn invalid_marker_is_left_out_and_keeps_valid_sibling() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let valid = tmp.path().join("good");
    repo(&valid);
    let invalid = tmp.path().join("bad");
    fs::create_dir(&invalid).unwrap();
    fs::write(invalid.join(".git"), "malformed").unwrap();
    fs::write(invalid.join("README.md"), "bad").unwrap();
    let root = Root {
        id: "r".into(),
        path: tmp.path().into(),
        folders: true,
        nested: true,
        single: false,
    };
    let batch = scan(&root, &[], &AtomicBool::new(false), &|_| {});
    // Left out and counted, not a partial pass.
    assert_eq!(batch.event.outcome, ScanOutcome::Complete);
    assert_eq!(batch.event.counters.skipped, 1);
    assert_eq!(batch.projects.len(), 1);
    assert_eq!(batch.projects[0].path, valid);
}

#[cfg(windows)]
#[test]
fn linked_marker_never_executes_git() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = tmp.path().join("root");
    fs::create_dir(&root).unwrap();
    repo(&tmp.path().join("external"));
    let status=Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path 'root/.git' -Target (Resolve-Path 'external/.git').Path -ErrorAction Stop | Out-Null"]).current_dir(tmp.path()).status().unwrap();
    assert!(status.success());
    let root = Root {
        id: "r".into(),
        path: root,
        folders: true,
        nested: true,
        single: false,
    };
    let batch = scan(&root, &[], &AtomicBool::new(false), &|_| {});
    // Left out and counted, not a partial pass.
    assert_eq!(batch.event.outcome, ScanOutcome::Complete);
    assert_eq!(batch.event.counters.skipped, 1);
    assert_eq!(batch.event.counters.git, 0);
    assert!(batch.projects.is_empty());
}

fn time_and_calls(path: &Path) -> (Option<i64>, u64) {
    let root = Root {
        id: "fixture".into(),
        path: path.into(),
        ..Root::default()
    };
    let start = discovery::git_invocations();
    let batch = scan(&root, &[], &AtomicBool::new(false), &|_| {});
    assert_eq!(
        batch.event.outcome,
        ScanOutcome::Complete,
        "{:?}",
        batch.event
    );
    assert_eq!(batch.projects.len(), 1);
    let calls = batch.event.counters.git;
    assert!(discovery::git_invocations() - start >= calls);
    (batch.projects[0].commit, calls)
}

#[test]
fn only_the_verified_commit_time_is_reused() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let path = temp.path().join("project");
    fs::create_dir(&path).unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    assert_eq!(time_and_calls(&path).0, None);
    git(&path, &["commit", "-q", "--allow-empty", "-m", "one"]);
    assert_eq!(time_and_calls(&path), (Some(1_600_000_000), 2));
    assert_eq!(time_and_calls(&path), (Some(1_600_000_000), 1));
    git_at(
        &path,
        &["commit", "-q", "--allow-empty", "-m", "two"],
        1_700_000_000,
    );
    assert_eq!(time_and_calls(&path), (Some(1_700_000_000), 2));
    git(&path, &["replace", "HEAD", "HEAD^"]);
    assert_eq!(time_and_calls(&path), (Some(1_700_000_000), 1));
    git(&path, &["pack-refs", "--all"]);
    assert_eq!(time_and_calls(&path), (Some(1_700_000_000), 1));
    git(
        &path,
        &[
            "--no-replace-objects",
            "worktree",
            "add",
            "--detach",
            "-q",
            "../alternate",
            "HEAD^",
        ],
    );
    assert_eq!(
        time_and_calls(&temp.path().join("alternate")),
        (Some(1_600_000_000), 1)
    );
    assert_eq!(time_and_calls(&path), (Some(1_700_000_000), 1));
}

#[test]
fn missing_object_or_ref_cannot_reuse_a_previous_date() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let path = temp.path().join("source");
    fs::create_dir(&path).unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    git(&path, &["commit", "-q", "--allow-empty", "-m", "seed"]);
    assert!(time_and_calls(&path).0.is_some());
    let branch = path.join(".git/refs/heads/main");
    let rev = fs::read_to_string(&branch).unwrap();
    let oid = rev.trim();
    let object = path.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    let parked = temp.path().join("absent");
    fs::rename(&object, &parked).unwrap();
    assert_eq!(time_and_calls(&path).0, None);
    fs::rename(&parked, &object).unwrap();
    assert_eq!(time_and_calls(&path), (Some(1_600_000_000), 1));
    fs::rename(branch, temp.path().join("missing-ref")).unwrap();
    assert_eq!(time_and_calls(&path).0, None);
}

fn single(path: &Path) -> Root {
    Root {
        id: identity(path).unwrap(),
        path: path.into(),
        single: true,
        ..Default::default()
    }
}

fn rejected(root: &Root) {
    let batch = scan(root, &[], &AtomicBool::new(false), &|_| {});
    assert_ne!(batch.event.outcome, ScanOutcome::Complete);
    assert!(batch.projects.is_empty());
    assert!(discovery::revalidate_single(&Candidate {
        id: root.id.clone(),
        path: root.path.clone(),
        kind: DiscoveryKind::Folder,
        ..Default::default()
    })
    .is_err());
}

#[test]
fn single_keeps_only_selected_markerless_directory_and_checks_identity() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let path = tmp.path().join("Sketches 漢");
    repo(&path.join("child"));
    fs::write(path.join("art.png"), "sample").unwrap();
    let root = single(&path);
    let batch = scan(&root, &[], &AtomicBool::new(false), &|_| {});
    assert_eq!(batch.event.outcome, ScanOutcome::Complete);
    assert_eq!(batch.event.counters.git, 0);
    assert_eq!(batch.projects.len(), 1);
    let c = &batch.projects[0];
    assert_eq!(c.kind, DiscoveryKind::Folder);
    assert_eq!(c.id, root.id);
    assert_eq!(c.path, path);
    discovery::revalidate_single(c).unwrap();
    assert!(discovery::revalidate(c).is_err());
    let excluded = scan(
        &root,
        &[tmp.path().into()],
        &AtomicBool::new(false),
        &|_| {},
    );
    assert_ne!(excluded.event.outcome, ScanOutcome::Complete);
    assert!(excluded.projects.is_empty());
    fs::rename(&path, tmp.path().join("original")).unwrap();
    rejected(&root);
    fs::create_dir(&path).unwrap();
    rejected(&root);
}

#[test]
fn single_refuses_generated_and_git_boundaries_even_after_selection() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let parent = tmp.path().join("checkout");
    for name in ["notes", "ignored", "target/art"] {
        let path = parent.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("README.md"), "fixture").unwrap();
    }
    rejected(&single(&parent.join("target/art")));
    let root = single(&parent.join("notes"));
    assert_eq!(
        scan(&root, &[], &AtomicBool::new(false), &|_| {})
            .event
            .outcome,
        ScanOutcome::Complete
    );
    repo(&parent);
    fs::write(parent.join(".gitignore"), "ignored/\n").unwrap();
    rejected(&root);
    rejected(&single(&parent));
    rejected(&single(&parent.join("ignored")));
    git(tmp.path(), &["init", "-q", "--bare", "bare.git"]);
    rejected(&single(&tmp.path().join("bare.git")));
    let malformed = tmp.path().join("malformed");
    fs::create_dir(&malformed).unwrap();
    fs::write(malformed.join(".git"), "broken").unwrap();
    rejected(&single(&malformed));
}

#[test]
fn tool_folders_and_folders_inside_a_folder_project_are_not_projects() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let project = tmp.path().join("app");
    for dir in [
        "",
        ".agents/skill",
        ".devenv/state",
        "docs-site",
        "sub/inner",
    ] {
        fs::create_dir_all(project.join(dir)).unwrap();
        fs::write(project.join(dir).join("README.md"), "x").unwrap();
    }
    fs::create_dir_all(tmp.path().join(".hidden-tool")).unwrap();
    fs::write(tmp.path().join(".hidden-tool/README.md"), "x").unwrap();
    // A skill outside any project is not a project either.
    fs::create_dir_all(tmp.path().join("skills/lint")).unwrap();
    fs::write(tmp.path().join("skills/lint/SKILL.md"), "x").unwrap();
    for child in [
        ".agents/tools",
        ".claude/hooks",
        "tools/.hidden/sub",
        "skills/lint/notes",
    ] {
        let folder = tmp.path().join(child);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("README.md"), "x").unwrap();
    }
    // A repository inside a folder project is still listed.
    let repo = project.join("tools/repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let cards = read(tmp.path(), true, true);
    let paths: Vec<_> = cards.iter().map(|c| c.path.clone()).collect();
    assert_eq!(paths, [project.clone(), repo.clone()], "{paths:?}");
    // When the selected location is itself a folder project, folders with
    // README files below it are not projects; repositories still are.
    let cards = read(&project, true, true);
    let paths: Vec<_> = cards.iter().map(|c| c.path.clone()).collect();
    assert_eq!(paths, [project, repo], "{paths:?}");
    for child in [".agents/tools/real", "skills/lint/notes/real"] {
        let git_repo = tmp.path().join(child);
        fs::create_dir_all(&git_repo).unwrap();
        git(&git_repo, &["init", "-q"]);
        assert!(read(tmp.path(), true, true)
            .iter()
            .any(|c| c.path == git_repo));
    }
}
