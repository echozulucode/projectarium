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
    let data = String::from_utf8(out.stdout).map_err(|_| "Unsupported Git path encoding")?;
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
