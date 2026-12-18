//! Deliberately ignored. Run with cargo test -p catalog --test git_scale -- --ignored --nocapture.
use catalog::Catalog;
use model::*;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const GROUPS: usize = 20;
const WIDTH: usize = 5;
const PROJECTS: usize = GROUPS * WIDTH + 5;
const WORKERS: usize = 3;

fn git(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    let out = cmd
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "fixture command {} failed", args[0]);
}

fn seed(root: &Path, n: usize) {
    let path = root.join(format!("sample-{n:03}"));
    fs::create_dir(&path).unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    let readme = path.join("README.md");
    fs::write(&readme, format!("# Sample {n:03}\nObservatory\n")).unwrap();
    git(&path, &["add", "README.md"]);
    git(&path, &["commit", "-qm", "baseline"]);
    if n >= GROUPS * WIDTH {
        return;
    }
    let group = n / WIDTH;
    let transport = match n % WIDTH {
        0 => "ssh://git@example.invalid:22/",
        1 => "https://EXAMPLE.invalid/",
        2 => "git@example.invalid:",
        _ => "https://example.invalid:443/",
    };
    // Only local config and cached refs. The fixture never clones or contacts a server.
    writeln!(fs::OpenOptions::new().append(true).open(path.join(".git/config")).unwrap(),
        "[remote \"origin\"]\n url = {transport}Team/Repo{group}.git\n fetch = +refs/heads/*:refs/remotes/origin/*\n[branch \"main\"]\n remote = origin\n merge = refs/heads/main").unwrap();
    git(&path, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    match n % WIDTH {
        1 => {
            fs::write(path.join("new.rs"), "staged").unwrap();
            git(&path, &["add", "new.rs"]);
        }
        2 => {
            fs::write(&readme, "saved work").unwrap();
            git(&path, &["stash", "push", "-q"]);
            fs::write(readme, "# Observatory\nUnstaged changes remain here.").unwrap();
        }
        3 => fs::write(path.join("fresh.rs"), "untracked").unwrap(),
        4 => git(&path, &["commit", "--allow-empty", "-qm", "local work"]),
        _ => (),
    }
}

// Hash the complete disposable input, including Git objects, index, refs and logs.
fn hashes(root: &Path) -> BTreeMap<String, [u8; 32]> {
    let mut paths = vec![root.to_owned()];
    let mut result = BTreeMap::new();
    while let Some(dir) = paths.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            assert!(!linked(&metadata));
            if metadata.is_dir() {
                paths.push(path);
                continue;
            }
            assert!(metadata.is_file());
            result.insert(
                path.strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
                Sha256::digest(fs::read(path).unwrap()).into(),
            );
        }
    }
    result
}

fn search(c: &Catalog, text: &str) -> Vec<ProjectSummary> {
    c.search(Query {
        text: text.into(),
        ..Default::default()
    })
    .unwrap()
}

#[test]
#[ignore = "105 disposable Git repositories and three observation workers"]
fn git_scale() {
    let t = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = t.path().join("Git samples α");
    fs::create_dir(&root).unwrap();
    let setup = Instant::now();
    thread::scope(|scope| {
        for worker in 0..WORKERS {
            let root = &root;
            scope.spawn(move || {
                for n in (worker..PROJECTS).step_by(WORKERS) {
                    seed(root, n)
                }
            });
        }
    });
    println!(
        "setup {PROJECTS} real repositories in {:?}",
        setup.elapsed()
    );
    let mut baseline = hashes(&root);
    let c = Catalog::at(t.path().join("state")).unwrap();
    c.add(root.clone(), false, false).unwrap();
    for (label, reads) in [("cold", PROJECTS as u64), ("warm", 0), ("edit", 1)] {
        if label == "edit" {
            assert!(
                hashes(&root) == baseline,
                "cold or warm scan changed a source file"
            );
            let edited = "sample-002/README.md";
            let data = "# Observatory\nLighthouse edit after the warm scan";
            fs::write(root.join(edited), data).unwrap();
            assert!(baseline
                .insert(edited.into(), Sha256::digest(data).into())
                .is_some());
        }
        let start = Instant::now();
        let events = c.scan(None, false, &|_| {}).unwrap();
        let event = &events[0];
        println!(
            "{label} {:?} {:?} {:?}",
            start.elapsed(),
            event.outcome,
            event.counters
        );
        assert_eq!(event.outcome, ScanOutcome::Complete);
        assert_eq!(event.counters.readmes, reads);
        if label != "cold" {
            assert_eq!(event.counters.git, PROJECTS as u64);
        }
        assert_eq!(search(&c, "observatory").len(), PROJECTS);
    }
    assert_eq!(search(&c, "lighthouse").len(), 1);
    let rows = search(&c, "");
    assert_eq!(rows.len(), PROJECTS);
    let start = Instant::now();
    let calls = discovery::git_invocations();
    let mut times = vec![];
    let results = thread::scope(|scope| {
        let mut workers = Vec::new();
        for worker in 0..WORKERS {
            let rows = &rows;
            let c = &c;
            workers.push(scope.spawn(move || {
                rows.iter()
                    .skip(worker)
                    .step_by(WORKERS)
                    .map(|row| {
                        let n = row
                            .candidate
                            .path
                            .file_name()
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .strip_prefix("sample-")
                            .unwrap()
                            .parse::<usize>()
                            .unwrap();
                        let o = c.observe(&row.candidate.id, 6);
                        (n, &row.candidate.id, o)
                    })
                    .collect::<Vec<_>>()
            }));
        }
        while workers.iter().any(|w| !w.is_finished()) {
            let query = Instant::now();
            assert_eq!(search(&c, "observatory").len(), PROJECTS);
            times.push(query.elapsed());
            thread::sleep(Duration::from_millis(100));
        }
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    let total = discovery::git_invocations() - calls;
    println!("Observation Git calls {total} for {PROJECTS} checkouts");
    times.sort();
    println!(
        "observation {:?}, {WORKERS} workers, {} concurrent searches p95 {:?}",
        start.elapsed(),
        times.len(),
        times[(times.len() * 95).div_ceil(100) - 1]
    );
    let mut groups = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut counts = [0usize; 6];
    for (n, id, result) in results {
        assert!(n < PROJECTS && seen.insert(n));
        let obs = result.unwrap();
        assert_eq!(&obs.id, id);
        let local = n >= GROUPS * WIDTH;
        let variant = if local { 0 } else { n % WIDTH };
        let g = obs.git;
        assert_eq!(
            g.remote,
            if local { "no_remote" } else { "origin" },
            "repo {n}"
        );
        if local {
            assert!(g.origin.is_none())
        } else {
            let key = g.origin.unwrap();
            assert_eq!(groups.entry(n / WIDTH).or_insert_with(|| key.clone()), &key);
        }
        assert_eq!(
            g.local_commits,
            Some(u64::from(local || variant == 4)),
            "repo {n}"
        );
        assert_eq!(g.stashes, Some(u64::from(variant == 2)), "repo {n}");
        assert_eq!(g.missing_upstream, Some(u64::from(local)), "repo {n}");
        let a = obs.activity;
        assert_eq!(a.staged, Some(variant == 1), "repo {n}");
        assert_eq!(a.unstaged, Some(variant == 2), "repo {n}");
        assert_eq!(a.untracked, Some(variant == 3), "repo {n}");
        assert_eq!(a.ignored, Some(false), "repo {n}");
        counts[if local { 5 } else { variant }] += 1;
    }
    assert_eq!(seen.len(), PROJECTS);
    assert_eq!(groups.values().collect::<BTreeSet<_>>().len(), GROUPS);
    assert!(
        hashes(&root) == baseline,
        "edit scan or observation changed a source file"
    );
    println!("verified {} distinct IDs, {GROUPS} groups, [clean, staged, unstaged+stash, untracked, ahead, no remote] = {counts:?}, {} source file hashes matched",seen.len(),baseline.len());
}
