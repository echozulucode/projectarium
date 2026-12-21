//! Read-only Git evidence. Verbose check-ignore can report negations as
//! successful matches, so the exit code alone never establishes exclusion.
use discovery::plumbing;
use model::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    source: String,
    line: String,
    pattern: String,
    pub local: bool,
}
impl Rule {
    pub fn negative(&self) -> bool {
        self.pattern.starts_with('!')
    }
    pub fn describe(&self) -> String {
        let source = if self.local {
            &self.source
        } else if self
            .source
            .replace('\\', "/")
            .ends_with(".git/info/exclude")
        {
            ".git/info/exclude"
        } else {
            "global excludes"
        };
        format!("{source}:{}: {}", self.line, self.pattern)
    }
}

pub fn tracked(dir: &Path) -> Res<BTreeSet<String>> {
    let out = plumbing(dir, &["ls-files", "--stage", "-z"], None)?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err("Cannot verify Git index".into());
    }
    tracked_from(&out.stdout)
}

/// Parse `ls-files --stage -z` output that the caller read successfully.
pub fn tracked_from(listing: &[u8]) -> Res<BTreeSet<String>> {
    let data = std::str::from_utf8(listing).map_err(|_| "Unsupported Git path encoding")?;
    let mut paths = BTreeSet::new();
    for rec in data.split_terminator('\0') {
        let (header, path) = rec.split_once('\t').ok_or("Invalid Git index record")?;
        if !header.ends_with(" 0") {
            return Err("Conflicted index entries".into());
        }
        if paths.len() >= super::LIMIT {
            return Err("Git index exceeds inspection limit".into());
        }
        paths.insert(path.into());
    }
    Ok(paths)
}

pub fn rules(dir: &Path, paths: &[&str]) -> Res<BTreeMap<String, Rule>> {
    // Git never re-includes anything inside an ignored folder, and
    // check-ignore reports the folder's own rule for everything below it.
    // So ask level by level and let descendants of an ignored folder take
    // its rule without a question: a node_modules or target with thousands
    // of files costs one lookup instead of thousands.
    let mut rules: BTreeMap<String, Rule> = BTreeMap::new();
    let mut levels: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for p in paths {
        levels.entry(p.matches('/').count()).or_default().push(p);
    }
    for level in levels.into_values() {
        let mut ask = Vec::new();
        for path in level {
            let inherited = path
                .match_indices('/')
                .map(|(i, _)| &path[..i])
                .find_map(|ancestor| rules.get(ancestor))
                .filter(|r| !r.pattern.starts_with('!'))
                .cloned();
            match inherited {
                Some(rule) => {
                    rules.insert(path.to_string(), rule);
                }
                None => ask.push(path),
            }
        }
        for (path, rule) in ask_rules(dir, &ask)? {
            rules.insert(path, rule);
        }
    }
    let bytes: usize = rules
        .values()
        .map(|r| r.pattern.len() + r.source.len())
        .sum();
    if bytes > 256 * 1024 * 1024 {
        return Err("Ignore evidence exceeds inspection limit".into());
    }
    Ok(rules)
}

fn ask_rules(dir: &Path, paths: &[&str]) -> Res<BTreeMap<String, Rule>> {
    let mut rules = BTreeMap::new();
    let mut bytes = 0;
    for chunk in paths.chunks(1024) {
        let input = chunk.iter().map(|p| format!("./{p}\0")).collect::<String>();
        let personal = check(dir, &input, chunk, false)?;
        // A configured excludesFile can have the same relative filename
        // as repository rules. Require independent repository evidence.
        let repo = check(dir, &input, chunk, true)?;
        for (path, mut rule) in personal {
            bytes += rule.pattern.len() + rule.source.len();
            if bytes > 16 * 1024 * 1024 {
                return Err("Ignore evidence exceeds inspection limit".into());
            }
            rule.local = (rule.source == ".gitignore" || rule.source.ends_with("/.gitignore"))
                && repo.get(&path) == Some(&rule)
                && (rule.source == ".gitignore"
                    || rule
                        .source
                        .strip_suffix(".gitignore")
                        .is_some_and(|p| path.starts_with(p)));
            rules.insert(path, rule);
        }
    }
    Ok(rules)
}

fn check(
    dir: &Path,
    input: &str,
    paths: &[&str],
    without_global: bool,
) -> Res<BTreeMap<String, Rule>> {
    let mut args = Vec::new();
    if without_global {
        args.extend(["-c", "core.excludesFile=/dev/null"]);
    }
    args.extend([
        "check-ignore",
        "--no-index",
        "--verbose",
        "--non-matching",
        "--stdin",
        "-z",
    ]);
    let out = plumbing(dir, &args, Some(input.as_bytes().to_owned()))?;
    if !matches!(out.status.code(), Some(0 | 1)) || !out.stderr.is_empty() {
        return Err("Git ignore rules unavailable".into());
    }
    let raw = String::from_utf8(out.stdout).map_err(|_| "Unsupported ignore encoding")?;
    let mut fields = raw.split_terminator('\0');
    let mut result = BTreeMap::new();
    for path in paths {
        let [Some(source), Some(line), Some(pattern), Some(echo)] =
            std::array::from_fn(|_| fields.next())
        else {
            return Err("Incomplete Git ignore response".into());
        };
        if echo.strip_prefix("./") != Some(*path) {
            return Err("Git ignore path mismatch".into());
        }
        if !source.is_empty() {
            result.insert(
                path.to_string(),
                Rule {
                    source: source.into(),
                    line: line.into(),
                    pattern: pattern.into(),
                    local: false,
                },
            );
        }
    }
    if fields.next().is_some() {
        return Err("Unexpected Git ignore records".into());
    }
    Ok(result)
}

/// Where a checkout keeps its Git data. In an ordinary checkout `.git` is
/// a folder; in a linked worktree or a submodule it is a file naming the
/// folder (`gitdir: ...`). `common` holds refs, objects and config: a linked
/// worktree shares its main repository's.
#[derive(Clone, Debug, PartialEq)]
pub struct GitDirs {
    pub own: std::path::PathBuf,
    pub common: std::path::PathBuf,
    /// `.git` is a file pointing elsewhere.
    pub pointer: bool,
}

/// None: the folder has no `.git` of its own (a plain folder project).
pub fn git_dirs(checkout: &Path) -> Res<Option<GitDirs>> {
    let marker = checkout.join(".git");
    let meta = match std::fs::symlink_metadata(&marker) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Unreadable Git marker".into()),
        Ok(m) => m,
    };
    if linked(&meta) {
        return Err("Linked Git marker".into());
    }
    let real_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !linked(&m));
    if meta.is_dir() {
        return Ok(Some(GitDirs {
            own: marker.clone(),
            common: marker,
            pointer: false,
        }));
    }
    if !meta.is_file() || meta.len() > 4096 {
        return Err("Unsupported Git marker".into());
    }
    let text = std::fs::read_to_string(&marker).map_err(|_| "Unreadable Git marker")?;
    let target = text
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("gitdir:"))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or("Unsupported Git marker")?;
    let own = std::path::PathBuf::from(target);
    let own = if own.is_absolute() {
        own
    } else {
        checkout.join(own)
    };
    if !real_dir(&own) {
        return Err("Git data folder missing or linked".into());
    }
    let common = match std::fs::read_to_string(own.join("commondir")) {
        Ok(rel) => {
            let rel = std::path::PathBuf::from(rel.trim());
            if rel.is_absolute() {
                rel
            } else {
                own.join(rel)
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => own.clone(),
        Err(_) => return Err("Unreadable shared Git folder".into()),
    };
    if !real_dir(&common) {
        return Err("Shared Git folder missing or linked".into());
    }
    Ok(Some(GitDirs {
        own,
        common,
        pointer: true,
    }))
}
