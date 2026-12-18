//! Ranking evidence only. No file bodies, status, worktree diffs or index updates.
use chrono::{DateTime, Months, Utc};
use discovery::plumbing;
use model::*;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    time::UNIX_EPOCH,
};

const LIMIT: usize = 100_000;
type Stamp = (u64, u32, u64);

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = plumbing(dir, args, None).ok()?;
    if !out.status.success() || !out.stderr.is_empty() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

#[derive(Clone, Copy, PartialEq)]
enum History {
    Complete,
    Unborn,
    Shallow,
    Unknown,
}

fn history(
    dir: &Path,
    a: &mut Activity,
    key: Option<&[u8; 32]>,
    signals: &mut GitSignals,
) -> History {
    let mut commit_count = 0;
    // Limit retained output and inspect all visible commit times (timestamps need not be monotone).
    let mut complete = false;
    let mut listing = git(
        dir,
        &[
            "rev-list",
            "--timestamp",
            "--max-count=100001",
            "HEAD",
            "--branches",
            "--",
        ],
    );
    // HEAD may point to an unborn branch even while other local branches have
    // commits. Never mistake an unreadable history for an empty repository.
    let unborn = listing.is_none()
        && plumbing(dir, &["rev-parse", "--verify", "--quiet", "HEAD"], None)
            .is_ok_and(|out| out.status.code() == Some(1) && out.stderr.is_empty());
    if unborn {
        listing = git(
            dir,
            &[
                "rev-list",
                "--timestamp",
                "--max-count=100001",
                "--branches",
                "--",
            ],
        );
    }
    if let Some(text) = listing {
        commit_count = text.lines().count();
        complete = commit_count <= LIMIT && (unborn || !text.is_empty());
        for line in text.lines() {
            let Some(t) = line
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<i64>().ok())
            else {
                complete = false;
                continue;
            };
            if t > a.checked {
                complete = false;
            }
            a.last_commit = Some(a.last_commit.map_or(t, |prev| prev.max(t)));
        }
    }
    if let Some(key) = key {
        let (git, shallow, detached) =
            discovery::signals_with_history(dir, key, complete.then_some(commit_count as u64));
        *signals = git;
        a.shallow = shallow;
        a.detached = detached;
    }
    if a.shallow.is_none() {
        a.shallow =
            git(dir, &["rev-parse", "--is-shallow-repository"]).and_then(|s| s.trim().parse().ok());
    }
    if a.detached.is_none() {
        a.detached = plumbing(dir, &["symbolic-ref", "--quiet", "HEAD"], None)
            .ok()
            .filter(|o| o.stderr.is_empty())
            .and_then(|o| match o.status.code() {
                Some(0) => Some(false),
                Some(1) => Some(true),
                _ => None,
            });
    }
    if !complete {
        a.notes.push(
            "Local history missing, unreadable, future-dated or over 100,000 commits.".into(),
        );
    }
    if a.shallow != Some(false) {
        a.notes.push("Shallow or unknown history depth.".into());
    }
    if !complete || a.detached.is_none() || a.shallow.is_none() {
        return History::Unknown;
    }
    if a.shallow == Some(true) {
        return History::Shallow;
    }
    if unborn {
        if a.detached != Some(false) {
            return History::Unknown;
        }
        a.notes
            .push("Current branch has no commits. Other local branches were checked.".into());
        return History::Unborn;
    }
    History::Complete
}

// Parsing --debug is intentionally strict. If Git changes the format, return unknown.
fn tracked(text: &str) -> Option<HashMap<String, Stamp>> {
    let mut map = HashMap::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (record, tail) = rest.split_once('\0')?;
        let (header, name) = record.split_once('\t')?;
        if !(header.starts_with("100644 ") || header.starts_with("100755 "))
            || !header.ends_with(" 0")
        {
            return None;
        }
        let mut lines = tail.splitn(6, '\n');
        lines.next()?.strip_prefix("  ctime: ")?;
        let (sec, nano) = lines.next()?.strip_prefix("  mtime: ")?.split_once(':')?;
        lines.next()?.strip_prefix("  dev: ")?;
        lines.next()?.strip_prefix("  uid: ")?;
        let size = lines
            .next()?
            .strip_prefix("  size: ")?
            .strip_suffix("\tflags: 0")?;
        rest = lines.next()?;
        if map.len() >= LIMIT
            || map
                .insert(
                    name.to_owned(),
                    (sec.parse().ok()?, nano.parse().ok()?, size.parse().ok()?),
                )
                .is_some()
        {
            return None;
        }
    }
    Some(map)
}

fn generated(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "node_modules"
            | "target"
            | "vendor"
            | "build"
            | "dist"
            | ".venv"
            | "venv"
            | ".cargo"
            | ".pnpm-store"
            | ".npm"
            | ".yarn"
            | "cargo_home"
            | ".gradle"
            | "coverage"
            | ".cache"
            | ".next"
            | "__pycache__"
            | ".tox"
            | "out"
            | ".vs"
            | ".idea"
            | "obj"
    )
}
fn relevant(name: &str) -> bool {
    let lower = name
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "dockerfile"
            | "makefile"
            | "justfile"
            | "rakefile"
            | "gemfile"
            | "cmakelists.txt"
            | "readme"
            | "license"
    ) || matches!(
        lower.rsplit_once('.').map(|(_, e)| e),
        Some(
            "rs" | "py"
                | "pyi"
                | "js"
                | "ts"
                | "jsx"
                | "tsx"
                | "mjs"
                | "cjs"
                | "css"
                | "scss"
                | "html"
                | "vue"
                | "svelte"
                | "cpp"
                | "c"
                | "cc"
                | "h"
                | "hpp"
                | "cs"
                | "csproj"
                | "sln"
                | "go"
                | "swift"
                | "java"
                | "kt"
                | "kts"
                | "sh"
                | "ps1"
                | "bat"
                | "gd"
                | "tscn"
                | "lua"
                | "rb"
                | "pl"
                | "php"
                | "dart"
                | "scala"
                | "sql"
                | "json"
                | "toml"
                | "yml"
                | "yaml"
                | "xml"
                | "ini"
                | "md"
                | "rst"
                | "zig"
                | "ex"
                | "exs"
                | "fs"
                | "vb"
                | "r"
                | "jl"
                | "hs"
                | "clj"
                | "m"
                | "mm"
                | "asm"
                | "cmake"
                | "mod"
                | "gradle"
                | "tf"
                | "proto"
                | "ipynb"
        )
    )
}
fn ignored(dir: &Path, paths: &[String]) -> Option<HashSet<String>> {
    let mut result = HashSet::new();
    for chunk in paths.chunks(2048) {
        let mut data = Vec::new();
        for p in chunk {
            data.extend_from_slice(b"./");
            data.extend_from_slice(p.as_bytes());
            data.push(0);
        }
        let out = plumbing(dir, &["check-ignore", "-z", "--stdin"], Some(data)).ok()?;
        if !matches!(out.status.code(), Some(0 | 1)) || !out.stderr.is_empty() {
            return None;
        }
        for p in String::from_utf8(out.stdout).ok()?.split_terminator('\0') {
            result.insert(p.strip_prefix("./")?.to_owned());
        }
    }
    Some(result)
}

fn measure(
    dir: &Path,
    git_project: bool,
    unborn: bool,
    individual: bool,
    a: &mut Activity,
) -> Option<u64> {
    let shared = SharedPaths::configured();
    if shared.contains(dir) {
        return None;
    }
    let mut index = if git_project {
        tracked(&git(
            dir,
            &["ls-files", "--cached", "--stage", "--debug", "-z"],
        )?)?
    } else {
        HashMap::new()
    };
    if unborn {
        // There is no HEAD tree for diff-index. Every indexed path is staged.
        a.staged = Some(!index.is_empty());
    }
    let mut queue = vec![(dir.to_owned(), String::new())];
    let mut others = Vec::new();
    let mut observations = Vec::new();
    let mut nested = Vec::new();
    let mut seen = 0;
    let mut drift = false;
    while let Some((base, prefix)) = queue.pop() {
        if !prefix.is_empty() {
            match fs::symlink_metadata(base.join(".git")) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Ok(_) if git_project && !index.keys().any(|name| name.starts_with(&prefix)) => {
                    nested.push(others.len());
                    others.push(prefix);
                    continue;
                }
                _ => return None,
            }
        }
        for entry in fs::read_dir(base).ok()? {
            seen += 1;
            if seen > LIMIT {
                return None;
            }
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            if name.eq_ignore_ascii_case(".git") {
                continue;
            }
            let rel = format!("{prefix}{name}");
            if model::locations::sensitive(&entry.path()) {
                return None;
            }
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            if linked(&meta) {
                return None;
            }
            if meta.is_dir() {
                if generated(&name) || shared.contains(&entry.path()) {
                    if git_project {
                        others.push(format!("{rel}/"));
                    }
                    continue;
                }
                queue.push((entry.path(), format!("{rel}/")));
                continue;
            }
            if !meta.is_file() {
                return None;
            }
            let m = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            let stamp = (m.as_secs(), m.subsec_nanos(), meta.len());
            let known = index.remove(&rel);
            if let Some(s) = known {
                drift |= stamp != s;
            } else if git_project {
                others.push(rel.clone());
            }
            if individual || known.is_some() || relevant(&rel) {
                observations.push((rel, m.as_secs() as i64));
            }
        }
    }
    if git_project {
        // Entries in excluded trees have no worktree comparison.
        let excluded = index.keys().any(|p| p.split('/').any(generated));
        drift |= index.keys().any(|p| !p.split('/').any(generated));
        if !excluded || drift {
            a.unstaged = Some(drift);
        }
    }
    // Batch nested boundary checks with untracked and generated paths.
    let ignored = ignored(dir, &others)?;
    if nested.iter().any(|&i| !ignored.contains(&others[i])) {
        a.unstaged = None;
        return None;
    }
    if git_project {
        let present = others
            .iter()
            .any(|p| !p.ends_with('/') && !ignored.contains(p));
        let skipped = others
            .iter()
            .any(|p| p.ends_with('/') && !ignored.contains(p));
        if !ignored.is_empty() || !skipped {
            a.ignored = Some(!ignored.is_empty());
        }
        if present || !skipped {
            a.untracked = Some(present);
        }
    }
    let mut count = 0;
    for (path, t) in observations {
        if ignored.contains(&path) {
            continue;
        }
        if t > a.checked {
            return None;
        }
        a.last_write = Some(a.last_write.map_or(t, |prev| prev.max(t)));
        if t >= a.since {
            count += 1
        }
    }
    Some(count)
}

pub fn assess(c: &Candidate, months: u32, now: i64) -> Res<Activity> {
    assess_inner(c, months, now, None, &mut GitSignals::default(), false)
}

/// An explicitly chosen folder may consist solely of artwork or documents.
/// Observe modification times without reading or indexing their contents.
pub fn assess_individual(c: &Candidate, months: u32, now: i64) -> Res<Activity> {
    if c.kind != DiscoveryKind::Folder {
        return Err("Expected a folder project".into());
    }
    assess_inner(c, months, now, None, &mut GitSignals::default(), true)
}

pub fn observe(
    c: &Candidate,
    months: u32,
    now: i64,
    key: &[u8; 32],
) -> Res<(GitSignals, Activity)> {
    let mut signals = GitSignals {
        remote: "not_applicable".into(),
        ..Default::default()
    };
    let activity = assess_inner(c, months, now, Some(key), &mut signals, false)?;
    if c.kind == DiscoveryKind::Bare {
        signals = discovery::signals(&c.path, key)
    }
    Ok((signals, activity))
}

fn assess_inner(
    c: &Candidate,
    months: u32,
    now: i64,
    key: Option<&[u8; 32]>,
    signals: &mut GitSignals,
    individual: bool,
) -> Res<Activity> {
    if !(1..=120).contains(&months) {
        return Err("Use 1 to 120 calendar months".into());
    }
    if identity(&c.path)? != c.id {
        return Err("Checkout identity changed".into());
    }
    let since = DateTime::<Utc>::from_timestamp(now, 0)
        .and_then(|t| t.checked_sub_months(Months::new(months)))
        .ok_or("Invalid assessment time")?
        .timestamp();
    let mut a = Activity {
        id: c.id.clone(),
        checked: now,
        months,
        since,
        rating: "unknown".into(),
        confidence: "unknown".into(),
        ..Default::default()
    };
    if c.kind == DiscoveryKind::Bare {
        a.scope = "Bare repository without source checkout".into();
        return Ok(a);
    }
    let is_git = c.kind != DiscoveryKind::Folder;
    a.notes.push(
        "File dates can reflect copies, clones and rebuilds. They do not establish human activity."
            .into(),
    );
    let history = if is_git {
        a.scope="Local HEAD and local branches by committer time. Tracked and nonignored source mtimes outside generated trees.".into();
        a.notes.push("Unstaged compares index size and mtime only. Drift may be incidental and matching metadata can hide edits.".into());
        a.notes.push("Ignored entries can include excluded artifact directories. Skipped contents may leave local badges unknown.".into());
        a.staged = plumbing(
            &c.path,
            &[
                "diff-index",
                "--cached",
                "--quiet",
                "--no-ext-diff",
                "--no-textconv",
                "HEAD",
                "--",
            ],
            None,
        )
        .ok()
        .filter(|o| o.stderr.is_empty())
        .and_then(|o| match o.status.code() {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        });
        history(&c.path, &mut a, key, signals)
    } else {
        a.scope = if individual {
            "Individual folder file modification times outside generated trees"
        } else {
            "Folder source and documentation mtimes outside generated trees"
        }
        .into();
        History::Complete
    };
    let complete = history == History::Complete;
    a.recent_paths = measure(
        &c.path,
        is_git,
        history == History::Unborn,
        individual,
        &mut a,
    );
    if a.recent_paths.is_none() {
        a.notes.push("Path coverage incomplete. Check linked, nested, sparse, inaccessible or future-dated paths, unsupported index entries or the 100,000-entry limit.".into());
        a.last_write = None;
    }
    let uncertain = is_git
        && (!complete
            || a.staged.is_none()
            || a.unstaged.is_none()
            || a.untracked.is_none()
            || a.ignored.is_none());
    a.confidence = if history == History::Unknown {
        "unknown"
    } else if !is_git || uncertain || a.recent_paths.is_none() {
        "limited"
    } else {
        "high"
    }
    .into();
    a.rating = match a.recent_paths {
        None => "unknown",
        _ if !complete || a.last_commit.is_some_and(|t| t >= since) => "review",
        Some(0) => "dormant",
        Some(1..=3) => "low",
        _ => "active",
    }
    .into();
    if history == History::Unborn
        && a.recent_paths == Some(0)
        && a.last_write.is_none()
        && a.last_commit.is_none()
        && a.unstaged.is_some()
        && a.untracked.is_some()
        && a.ignored.is_some()
    {
        a.folder_modified = fs::symlink_metadata(&c.path)
            .ok()
            .filter(|m| m.is_dir() && !linked(m))
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .filter(|&t| t > 0 && t <= now);
        if a.folder_modified.is_some() {
            a.notes.push("Folder modification time is a limited age estimate only. It cannot establish a source edit or human activity.".into());
        }
    }
    Ok(a)
}
