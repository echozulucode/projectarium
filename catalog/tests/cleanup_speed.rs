#![cfg(windows)]
//! Where the time goes in preparing and performing a Clean, on a disposable
//! project with a realistic `node_modules` (40,000 files in 2,000 packages).
//! Compared with the plain recursive delete File Explorer-like tools do.
//! `just cleanup-speed`.
use catalog::Catalog;
use model::PreviewMode::Artifacts;
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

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
            "commit.gpgSign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

const PACKAGES: usize = 2_000;
const FILES: usize = 20;

/// An npm project whose `node_modules` holds PACKAGES × FILES small files,
/// a few of them read-only as some packages ship them.
fn project(path: &Path) {
    fs::create_dir_all(path).unwrap();
    fs::write(path.join("package.json"), r#"{"name":"studio"}"#).unwrap();
    fs::write(path.join(".gitignore"), "/node_modules/\n").unwrap();
    let modules = path.join("node_modules");
    fs::create_dir_all(&modules).unwrap();
    fs::write(
        modules.join(".package-lock.json"),
        r#"{"lockfileVersion":3}"#,
    )
    .unwrap();
    let body = vec![b'x'; 2_000];
    for p in 0..PACKAGES {
        let dir = modules.join(format!("pkg{p}/lib"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.parent().unwrap().join("package.json"), b"{}").unwrap();
        for f in 1..FILES {
            fs::write(dir.join(format!("m{f}.js")), &body).unwrap();
        }
        if p % 500 == 0 {
            let file = dir.join("m1.js");
            let mut perms = fs::metadata(&file).unwrap().permissions();
            perms.set_readonly(true);
            fs::set_permissions(&file, perms).unwrap();
        }
    }
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["add", "package.json", ".gitignore"]);
    git(path, &["commit", "-qm", "baseline"]);
}

fn time<T>(label: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let out = f();
    let elapsed = start.elapsed();
    eprintln!("{label:<34} {:>8.2} s", elapsed.as_secs_f64());
    (out, elapsed)
}

#[test]
#[ignore = "times preparing and performing a Clean on a 40,000-file node_modules"]
fn cleanup_phase_times() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let root = temp.path().join("work");
    let app = root.join("app");
    let (_, _) = time("create fixture", || project(&app));
    // Baseline: the same tree deleted the plain way.
    let plain = root.join("plain");
    project(&plain);
    let modules = plain.join("node_modules");
    for e in walk(&modules) {
        let mut p = fs::metadata(&e).unwrap().permissions();
        if p.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            fs::set_permissions(&e, p).unwrap();
        }
    }
    time("baseline: remove_dir_all", || {
        fs::remove_dir_all(&modules).unwrap()
    });

    let cat = Catalog::at(temp.path().join("state")).unwrap();
    let bin = temp.path().join("recycle-bin");
    fs::create_dir_all(&bin).unwrap();
    cat.simulate_recycle_bin(Some(bin));
    cat.add(root.clone(), false, true).unwrap();
    time("scan", || cat.scan(None, false, &|_| {}).unwrap());
    let id = model::identity(&app).unwrap();
    time("background check (warm)", || {
        cat.warm_cleanup(vec![id.clone()], Artifacts).unwrap()
    });
    let ((plan, _, _), _) = time("prepare: saved review", || {
        cat.cleanup_inventory(vec![id.clone()], Artifacts, |_, _, _| {})
            .unwrap()
    });
    assert!(!plan.entries.is_empty(), "nothing offered");
    let ((fresh, _), _) = time("prepare: fresh review", || {
        cat.cleanup_inspection(vec![id.clone()], Artifacts, |_, _, _| {})
            .unwrap()
    });
    let selected = fresh.entries.iter().map(|e| e.id.clone()).collect();
    let before = cat.analysis_metrics().unwrap();
    let (receipt, _) = time("perform: confirm and delete", || {
        cat.confirm_cleanup(fresh.operation_id, selected, vec![], |_, _, _| {})
            .unwrap()
    });
    for (kind, stage) in cat.analysis_metrics().unwrap().kinds {
        let earlier = before.kinds.get(&kind).map_or(0, |m| m.measured_ms);
        eprintln!("  stage {kind} {} ms", stage.measured_ms - earlier);
    }
    for item in &receipt.items {
        eprintln!("  {} {}", item.status, item.message);
    }
    assert!(receipt.items.iter().all(|r| r.status == "deleted"));
    assert!(!app.join("node_modules").exists());
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
