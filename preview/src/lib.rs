//! On-demand evidence only. No item confers authority to act on a path.
mod git;
mod walk;
use model::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use walk::Entry;
pub use walk::{
    dependency_folder, disposable, environment_marker, next_build, pnpm_modules, source_summary,
    unity_package_cache,
};

const LIMIT: usize = 100_000;
const MAX_ITEMS: usize = 5_000;

/// Repeat Git's decision without walking or opening the exclusively pinned
/// file. The caller separately checks HEAD and index immunity.
pub fn recheck_local_rule(root: &Path, relative: &str, reviewed: &str) -> Res<()> {
    let rules = git::rules(root, &[relative])?;
    match rules.get(relative) {
        Some(rule) if rule.local && !rule.negative() && rule.describe() == reviewed => Ok(()),
        _ => Err("Repository ignore rule changed or no longer applies".into()),
    }
}

pub fn inspect(c: &Candidate, mode: PreviewMode) -> Res<Inspection> {
    inspect_with_sizes(c, mode, &mut |_| None)
}

/// For inventory display only. Call inspect without hints for every safety check.
pub fn inspect_with_sizes(
    c: &Candidate,
    mode: PreviewMode,
    sizes: &mut dyn FnMut(&str) -> Option<u64>,
) -> Res<Inspection> {
    if !matches!(c.kind, DiscoveryKind::Git | DiscoveryKind::Nested) || identity(&c.path)? != c.id {
        return Err("Unsupported checkout or changed identity".into());
    }
    match inspect_tree(&c.path, mode, sizes).and_then(bounded_report) {
        Ok(view) => Ok(view),
        Err(reason) => Ok(Inspection {
            items: vec![],
            blockers: vec![reason],
        }),
    }
}

fn bounded_report(view: Inspection) -> Res<Inspection> {
    let size = view
        .items
        .iter()
        .map(|i| i.path.len() + i.reason.len() + i.rule.as_ref().map_or(0, String::len))
        .sum::<usize>()
        + view.blockers.iter().map(String::len).sum::<usize>();
    if view.items.len() > MAX_ITEMS || size > 2 * 1024 * 1024 {
        return Err("Report exceeds inspection limit. No partial recommendations.".into());
    }
    Ok(view)
}

fn context(tree: &BTreeMap<String, Entry>, path: &str) -> Option<(&'static str, bool)> {
    let (base, name) = path
        .rsplit_once('/')
        .map_or(("", path), |(p, n)| (&path[..p.len() + 1], n));
    let file = |p: &str| matches!(tree.get(p), Some(Entry::File(_)));
    match name {
        "target" => Some(("Cargo.toml", file(&format!("{base}Cargo.toml")))),
        "node_modules" => Some((
            "package.json or pnpm-workspace.yaml",
            file(&format!("{base}package.json")) || file(&format!("{base}pnpm-workspace.yaml")),
        )),
        _ => None,
    }
}

/// Apparent bytes in recognized build folders and environments. This
/// listing-only estimate includes tracked files and never grants cleanup
/// permission.
pub fn output_bytes(c: &Candidate, canceled: &dyn Fn() -> bool) -> Res<u64> {
    if !matches!(c.kind, DiscoveryKind::Git | DiscoveryKind::Nested) || identity(&c.path)? != c.id {
        return Err("Unsupported or replaced project".into());
    }
    if SharedPaths::configured().contains(&c.path) {
        return Err("Checkout lies inside configured cache storage".into());
    }
    walk::output_bytes(&c.path, canceled)
}

/// SQLite can keep committed changes in companion files outside the main
/// database. Never offer these as ordinary ignored scratch files.
pub fn database_member(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    matches!(
        name.rsplit_once('.').map(|(_, ext)| ext),
        Some("db" | "sqlite" | "sqlite3" | "db3" | "s3db")
    ) || ["-wal", "-shm", "-journal"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

fn sensitive(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    database_member(path)
        || name.starts_with(".env")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || matches!(
            name.as_str(),
            ".npmrc" | ".pypirc" | ".gitignore" | ".gitattributes" | "credentials" | "secrets.json"
        )
        || path.split('/').any(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                ".vscode"
                    | ".idea"
                    | ".vs"
                    | ".ssh"
                    | ".cargo"
                    | ".pnpm-store"
                    | "registry"
                    | "cargo_home"
                    | ".yarn"
                    | "vendor"
            )
        })
        || matches!(
            name.rsplit('.').next(),
            Some(
                "pem"
                    | "key"
                    | "crt"
                    | "pfx"
                    | "p12"
                    | "db"
                    | "sqlite"
                    | "sqlite3"
                    | "sql"
                    | "mp4"
                    | "mov"
                    | "wav"
                    | "mp3"
                    | "mkv"
                    | "webm"
                    | "kdbx"
                    | "bak"
            )
        )
}

fn project_path(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.into()
    }
}

fn inspect_tree(
    dir: &Path,
    mode: PreviewMode,
    sizes: &mut dyn FnMut(&str) -> Option<u64>,
) -> Res<Inspection> {
    let tree = walk::walk(dir, sizes)?;
    let tracked = git::tracked(dir)?;
    let tracked_keys: BTreeSet<_> = tracked.iter().map(|p| project_path(p)).collect();
    let paths = tree
        .iter()
        .filter(|(_, e)| !matches!(e, Entry::Block(_)))
        .map(|(p, _)| p.as_str())
        .collect::<Vec<_>>();
    let rules = git::rules(dir, &paths)?;
    let mut result = Inspection::default();
    let mut artifacts: BTreeMap<String, PreviewItem> = BTreeMap::new();
    let mut grouped = BTreeSet::new();
    // Decide per folder so moving one approved folder cannot change another's report.
    let compact: BTreeSet<_> = ["node_modules", "venv", ".venv", "target"]
        .into_iter()
        .filter(|name| {
            let prefix = format!("{name}/");
            tree.range(prefix.clone()..)
                .take_while(|(p, _)| p.starts_with(&prefix))
                .nth(MAX_ITEMS / 5)
                .is_some()
        })
        .collect();
    let mut owners: BTreeMap<&str, &str> = BTreeMap::new();
    for (path, entry) in &tree {
        if result.items.len() + artifacts.len() > MAX_ITEMS {
            return Err("Report exceeds inspection limit. No partial recommendations.".into());
        }
        let parent = path.rsplit_once('/').map_or("", |(p, _)| p);
        let owner = owners.get(parent).copied();
        let rule = rules.get(path);
        let evidence = rule.map(git::Rule::describe);
        if let Entry::Environment(size) = entry {
            if let Some(root) = owner {
                // Inside a build folder: part of that folder's size.
                owners.insert(path, root);
                let item = artifacts.get_mut(root).unwrap();
                item.bytes = item.bytes.and_then(|n| n.checked_add(*size));
                continue;
            }
            let mut item = PreviewItem {
                path: path.clone(),
                group: "environment".into(),
                decision: "review".into(),
                reason: if path.rsplit('/').next() == Some("node_modules") {
                    if walk::pnpm_modules(&dir.join(path)) {
                        "Packages installed by pnpm, reinstalled by pnpm install. Deleted as one folder. pnpm shares most files with its store, so less space may be freed than shown; the result shows what was freed."
                    } else {
                        "Installed packages, reinstalled by npm install or yarn. Deletes all untracked package and cache files, including private-looking names."
                    }
                } else if path.rsplit('/').next() == Some("target") {
                    "Cargo build output, rebuilt by cargo build. Deletes all untracked package and cache files, including private-looking names."
                } else if let Some(reason) = walk::engine_build(&dir.join(path)) {
                    reason
                } else if walk::next_build(&dir.join(path)) {
                    "Next.js build output, including its cache, rebuilt by next build or next dev. Deletes all untracked package and cache files, including private-looking names. Stop a running dev server first."
                } else if path.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case("PackageCache")) {
                    "Unity package cache (Library/PackageCache), rebuilt by Unity from Packages/manifest.json. Deletes all untracked package and cache files, including private-looking names."
                } else {
                    "Python environment (pyvenv.cfg or conda-meta). Deleted as one folder; private and tracked files block deletion."
                }
                .into(),
                rule: evidence.clone(),
                bytes: Some(*size),
            };
            if tracked_keys.contains(&project_path(path)) {
                block(&mut item, "Environment folder is itself tracked by Git");
            }
            let prefix = format!("{}/", project_path(path));
            if let Some(tracked) = tracked_keys
                .range(prefix.clone()..)
                .next()
                .filter(|p| p.starts_with(&prefix))
            {
                block(
                    &mut item,
                    &format!("Tracked file inside the environment: {tracked}"),
                );
            }
            // The folder's own name may be anything (even .env): the marker
            // decides. Its location must still be ordinary.
            let parent_sensitive = path.rsplit_once('/').is_some_and(|(p, _)| sensitive(p));
            if parent_sensitive || rule.is_some_and(|r| r.negative() || !r.local) {
                block(&mut item, "Protected location, external or negated rule");
            }
            if item.decision == "blocked" {
                result
                    .blockers
                    .push(format!("{}: {}", item.path, item.reason));
            }
            result.items.push(item);
            continue;
        }
        if owner.is_none() && *entry == Entry::Directory {
            if let Some((marker, valid)) = context(&tree, path) {
                let mut item = PreviewItem {
                    path: path.clone(),
                    group: "artifact".into(),
                    decision: "review".into(),
                    reason: format!("Local {marker} context. Verify ownership and all contents."),
                    rule: evidence.clone(),
                    bytes: Some(0),
                };
                if !valid {
                    block(&mut item, &format!("Missing or unsafe {marker}"));
                }
                if tracked_keys.contains(&project_path(path)) {
                    block(&mut item, "Artifact root is itself tracked by Git");
                }
                let prefix = format!("{}/", project_path(path));
                if let Some(tracked) = tracked_keys
                    .range(prefix.clone()..)
                    .next()
                    .filter(|p| p.starts_with(&prefix))
                {
                    block(&mut item, &format!("Tracked descendant {tracked}"));
                }
                if sensitive(path) || rule.is_some_and(|r| r.negative() || !r.local) {
                    block(&mut item, "Protected location, external or negated rule");
                }
                artifacts.insert(path.clone(), item);
                owners.insert(path, path);
                continue;
            }
        }
        if let Some(root) = owner {
            owners.insert(path, root);
            if let Entry::File(size) = entry {
                let item = artifacts.get_mut(root).unwrap();
                item.bytes = item.bytes.and_then(|n| n.checked_add(*size));
                if item.bytes.is_none() {
                    block(item, "Unknown apparent size")
                }
            }
        }
        let indexed = tracked_keys.contains(&project_path(path));
        let (group, decision, reason) = match entry {
            Entry::Block(reason) => ("protected", "blocked", *reason),
            Entry::Shared => ("protected","preserve","Shared or vendored directory. Contents excluded."),
            Entry::Repository
                if mode == PreviewMode::Squeaky
                    && !indexed
                    && rule.is_some_and(|r| r.local && !r.negative()) =>
            {
                (
                    "reference",
                    "blocked",
                    "Ignored nested Git boundary. Recoverability unknown.",
                )
            }
            Entry::Repository => ("protected", "blocked", "Nested repository or submodule"),
            _ if indexed && (owner.is_some() || rule.is_some()) => {
                ("protected", "preserve", "Tracked by Git")
            }
            _ if indexed => continue,
            _ if rule.is_some_and(|r| r.negative()) => {
                ("protected", "preserve", "Negated ignore rule")
            }
            _ if rule.is_some_and(|r| !r.local) => (
                "protected",
                "preserve",
                "External exclusions are not repository rules",
            ),
            _ if sensitive(path) && (owner.is_some() || rule.is_some())
                && !matches!(path.as_str(), ".venv/.gitignore"|"venv/.gitignore") => (
                "protected",
                "preserve",
                "Potential local data or shared storage",
            ),
            Entry::File(_) if owner.is_some() => (
                "artifact",
                "review",
                "Untracked artifact content. Verify individually, local edits and ownership unknown.",
            ),
            _ if owner.is_some() => continue,
            Entry::Directory if rule.is_some() && mode==PreviewMode::Squeaky
                && !path.match_indices('/').any(|(i,_)|grouped.contains(&path[..i])) => {
                grouped.insert(path.as_str());
                ("ignored_folder","review","Ignored folder. Only verified scratch output can move.")
            }
            Entry::File(_) if rule.is_some() && mode == PreviewMode::Squeaky => (
                "ignored",
                "review",
                "Untracked repository exclusion. Requires individual review.",
            ),
            _ => continue,
        };
        if owner.is_none()
            && mode == PreviewMode::Artifacts
            && decision == "preserve"
            && *entry != Entry::Shared
        {
            continue;
        }
        if let Some(root) = owner.filter(|_| decision != "review") {
            block(
                artifacts.get_mut(root).unwrap(),
                &format!("{reason} at {path}"),
            );
        }
        if decision == "blocked" {
            result.blockers.push(format!("{path}: {reason}"));
        }
        // Large layouts are verified as a tree by the action engine. Keep all
        // blockers and the aggregate size without overflowing the report.
        if decision == "review" && owner.is_some_and(|p| compact.contains(p)) {
            continue;
        }
        result.items.push(PreviewItem {
            path: path.clone(),
            group: group.into(),
            decision: decision.into(),
            reason: reason.into(),
            rule: evidence,
            bytes: match entry {
                Entry::File(n) if owner.is_none() => Some(*n),
                _ => None,
            },
        });
    }
    for item in artifacts.into_values() {
        if item.decision == "blocked" {
            result
                .blockers
                .push(format!("{}: {}", item.path, item.reason));
        }
        result.items.push(item);
    }
    result.items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(result)
}

fn block(item: &mut PreviewItem, reason: &str) {
    if item.decision != "blocked" {
        item.decision = "blocked".into();
        item.reason = reason.into();
        item.bytes = None;
    }
}
