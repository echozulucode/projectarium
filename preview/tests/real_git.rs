use model::*;
use preview::inspect;
use std::{fs, path::Path, process::Command};

fn git(dir: &Path, args: &[&str]) {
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
    let out = git
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".empty"))
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
}
struct Fixture {
    _temp: tempfile::TempDir,
    c: Candidate,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let path = temp.path().join("Crème & Demo");
        fs::create_dir(&path).unwrap();
        git(&path, &["init", "-q"]);
        let global = temp.path().join("personal");
        fs::write(&global, "*.personal\n*.collision\n").unwrap();
        git(
            &path,
            &["config", "core.excludesFile", global.to_str().unwrap()],
        );
        Self {
            _temp: temp,
            c: Candidate {
                id: identity(&path).unwrap(),
                path,
                ..Default::default()
            },
        }
    }
    fn add(&self, p: &str, data: &str) {
        let file = self.c.path.join(p);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, data).unwrap();
    }
    fn run(&self, mode: PreviewMode) -> Inspection {
        inspect(&self.c, mode).unwrap()
    }
}
fn item<'a>(view: &'a Inspection, path: &str) -> &'a PreviewItem {
    view.items
        .iter()
        .find(|i| i.path == path)
        .unwrap_or_else(|| panic!("Missing {path} in {view:?}"))
}
#[test]
fn rule_sources_negations_and_reference() {
    let f = Fixture::new();
    f.add(".gitignore", "*.tmp\nrefs-local/\n.env*\n*.collision\n");
    f.add("nested/.gitignore", "!saved.tmp\n*.log\n");
    f.add(".git/info/exclude", "*.db\n*.collision\n");
    for p in [
        "nested/saved.tmp",
        "nested/trace.log",
        "a.collision",
        "a.personal",
        "local.db",
        ".env.prod",
        "-文 & 1.tmp",
        "visible",
    ] {
        f.add(p, "abc");
    }
    f.add("refs-local/clone/content", "hidden");
    git(&f.c.path.join("refs-local/clone"), &["init", "-q"]);
    let v = f.run(PreviewMode::Squeaky);
    for (p, decision, source) in [
        (
            "nested/saved.tmp",
            "preserve",
            "nested/.gitignore:1: !saved.tmp",
        ),
        ("nested/trace.log", "review", "nested/.gitignore:2: *.log"),
        ("a.collision", "review", ".gitignore:4: *.collision"),
        ("a.personal", "preserve", "global excludes"),
        ("local.db", "preserve", ".git/info/exclude"),
        (".env.prod", "preserve", ".gitignore"),
        ("-文 & 1.tmp", "review", ".gitignore"),
        ("refs-local/clone", "blocked", "refs-local/"),
    ] {
        let i = item(&v, p);
        assert_eq!(i.decision, decision, "{i:?}");
        assert!(i.rule.as_ref().is_some_and(|r| r.contains(source)), "{i:?}");
    }
    assert_eq!(item(&v, "refs-local/clone").group, "reference");
    assert!(!v
        .items
        .iter()
        .any(|i| i.path == "visible" || i.path.ends_with("content")));
}
#[test]
fn tracked_immunity_and_artifacts() {
    let f = Fixture::new();
    f.add(".gitignore", "target/\nnode_modules/\n.venv/\n");
    f.add("Cargo.toml", "[workspace]");
    f.add("package.json", "{}");
    f.add("node_modules/module/x.js", "demo");
    f.add(".venv/pyvenv.cfg", "version=3");
    f.add("target/深/keep", "keep");
    f.add("unowned/target/file", "unknown");
    git(&f.c.path, &["add", "-f", "--", "target/深/keep"]);
    let before = fs::read(f.c.path.join(".git/index")).unwrap();
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let v = f.run(mode);
        assert_eq!(item(&v, "target").decision, "blocked");
        assert!(item(&v, "target").reason.contains("target/深/keep"));
        assert_eq!(item(&v, "node_modules").bytes, Some(4));
        assert_eq!(item(&v, "node_modules").decision, "review");
        assert_eq!(item(&v, ".venv").decision, "review");
        // PA-I72: a `target` without Cargo.toml is an ordinary folder:
        // never blocked, and offered by Deep clean through its ignore rule.
        assert!(!v.blockers.iter().any(|b| b.contains("unowned")), "{v:?}");
        let unowned = v.items.iter().find(|i| i.path == "unowned/target");
        match mode {
            PreviewMode::Artifacts => assert!(unowned.is_none(), "{v:?}"),
            PreviewMode::Squeaky => assert_eq!(unowned.unwrap().decision, "review"),
        }
    }
    assert_eq!(before, fs::read(f.c.path.join(".git/index")).unwrap());
}
#[test]
fn shared_data_blocks_parent() {
    let f = Fixture::new();
    f.add("Cargo.toml", "[workspace]");
    f.add("target/cache", "local");
    fs::hard_link(
        f.c.path.join("target/cache"),
        f._temp.path().join("external"),
    )
    .unwrap();
    // Whole folder: deleting removes only this name; the other copy stays.
    let v = f.run(PreviewMode::Artifacts);
    assert_eq!(item(&v, "target").decision, "review");
    assert!(!v.items.iter().any(|i| i.path == "target/cache"));
}

#[test]
fn replaced_file_and_local_content_are_explicit() {
    let f = Fixture::new();
    f.add("Cargo.toml", "[workspace]");
    f.add("target", "previously a file");
    git(&f.c.path, &["add", "target"]);
    fs::rename(f.c.path.join("target"), f.c.path.join("old")).unwrap();
    f.add("target/handmade.txt", "personal");
    f.add("target/.pnpm-store/cache", "shared");
    f.add("target/.cargo/registry/asset", "shared");
    let v = f.run(PreviewMode::Artifacts);
    assert_eq!(item(&v, "target").decision, "blocked");
    assert!(item(&v, "target").reason.contains("itself tracked"));
    assert!(!v
        .items
        .iter()
        .any(|i| i.path.contains("/registry/") || i.path.ends_with("/cache")));
}

#[cfg(windows)]
#[test]
fn exclusive_windows_handle_blocks_artifact() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::new();
    f.add("Cargo.toml", "[workspace]");
    f.add("target/locked", "locked");
    let _lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(f.c.path.join("target/locked"))
        .unwrap();
    // The review lists the folder; deletion opens every member first, so a
    // locked file stops it before anything is removed.
    let v = f.run(PreviewMode::Artifacts);
    assert_eq!(item(&v, "target").decision, "review");
    assert!(!v.items.iter().any(|i| i.path == "target/locked"));
}

#[cfg(windows)]
#[test]
fn denied_directory_blocks_instead_of_reporting_empty() {
    let f = Fixture::new();
    f.add("Cargo.toml", "[workspace]");
    f.add("target/private/keep", "synthetic");
    // Only change the DACL of this newly-created fixture directory. Remove
    // the temporary deny entry before assertions or TempDir teardown.
    let denied = f.c.path.join("target/private");
    let acl = |args: &[&str]| {
        Command::new("icacls.exe")
            .arg(&denied)
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(acl(&["/deny", "*S-1-1-0:(RD)"]));
    let inaccessible = fs::read_dir(&denied).is_err();
    let view = std::panic::catch_unwind(|| f.run(PreviewMode::Artifacts));
    assert!(acl(&["/remove:d", "*S-1-1-0"]));
    assert!(inaccessible);
    let view = view.unwrap();
    assert!(
        view.blockers
            .iter()
            .any(|s| s.contains("target: Contains a folder that cannot be read")),
        "{view:?}"
    );
    assert_eq!(item(&view, "target").decision, "blocked");
    assert_eq!(
        fs::read_to_string(denied.join("keep")).unwrap(),
        "synthetic"
    );
}

#[cfg(windows)]
#[test]
fn junction_inside_a_dependency_folder_is_never_followed() {
    let f = Fixture::new();
    f.add("package.json", "{}");
    f.add("node_modules/local", "synthetic");
    let external = f._temp.path().join("outside");
    fs::create_dir(&external).unwrap();
    fs::write(external.join("invisible"), "external").unwrap();
    let status=Command::new("powershell.exe")
        .current_dir(&f.c.path)
        .args(["-NoProfile","-NonInteractive","-Command",
        "New-Item -ItemType Junction -Path 'node_modules/link' -Target (Resolve-Path '../outside').Path -ErrorAction Stop | Out-Null"])
        .status().unwrap();
    assert!(status.success());
    let report = f.run(PreviewMode::Squeaky);
    // Offered whole; the link is removed as a link and never entered.
    assert_eq!(item(&report, "node_modules").decision, "review");
    assert_eq!(item(&report, "node_modules").bytes, Some(9));
    assert!(!report.items.iter().any(|i| i.path.contains("invisible")));
    // A repository inside a dependency folder keeps the whole folder.
    f.add("node_modules/cloned/.git/HEAD", "ref: refs/heads/main");
    let report = f.run(PreviewMode::Squeaky);
    assert_eq!(item(&report, "node_modules").decision, "blocked");
}

#[test]
fn large_dependency_tree_keeps_totals_and_protection() {
    let f = Fixture::new();
    f.add("package.json", "{}");
    f.add(".gitignore", "node_modules/\n");
    for n in 0..5001 {
        f.add(&format!("node_modules/demo/{n}.js"), "1234");
    }
    let view = f.run(PreviewMode::Artifacts);
    assert!(view.blockers.is_empty(), "{:?}", view.blockers);
    assert_eq!(item(&view, "node_modules").bytes, Some(20004));
    assert_eq!(view.items.len(), 1);
    // Installed packages may carry any file names; the folder goes whole.
    f.add("node_modules/demo/.env", "private");
    let still = f.run(PreviewMode::Artifacts);
    assert_eq!(item(&still, "node_modules").decision, "review");
}

#[cfg(windows)]
#[test]
fn hard_links_do_not_keep_target_from_being_cleaned() {
    let f = Fixture::new();
    f.add("Cargo.toml", "[package]");
    f.add(".gitignore", "target/\n");
    f.add("target/debug/deps/output.exe", "fixture");
    let file = f.c.path.join("target/debug/deps/output.exe");
    fs::hard_link(&file, f.c.path.join("target/debug/output.exe")).unwrap();
    let local = f.run(PreviewMode::Artifacts);
    assert_eq!(item(&local, "target").decision, "review");
    // A second name outside: deleting removes only the name inside target.
    fs::hard_link(&file, f._temp.path().join("external.exe")).unwrap();
    let shared = f.run(PreviewMode::Artifacts);
    assert_eq!(item(&shared, "target").decision, "review");
}

#[test]
fn size_check_counts_nested_outputs_once_and_stops_when_canceled() {
    let f = Fixture::new();
    let measure = || preview::output_bytes(&f.c, &|| false);
    f.add("src/input", "not build output");
    assert_eq!(measure().unwrap(), 0);
    f.add("pkg/package.json", "{}");
    f.add("pkg/node_modules/sub/package.json", "{}");
    f.add("pkg/node_modules/sub/node_modules/code", "abc");
    f.add("Cargo.toml", "");
    f.add("target/debug/file", "1234");
    assert_eq!(measure().unwrap(), 9);
    let count = std::cell::Cell::new(0);
    assert!(preview::output_bytes(&f.c, &|| {
        count.set(count.get() + 1);
        count.get() > 4
    })
    .unwrap_err()
    .contains("canceled"));
    // Sizes come from listings only: a repository inside a build folder is
    // counted as part of it (an estimate; Clean still protects it).
    f.add("target/other/.git/config", "xy");
    assert_eq!(measure().unwrap(), 11);
}
