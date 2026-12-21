//! PA-I72: read-only library sweep. Reviews every project under the owner's
//! configured roots in both scopes through a throwaway catalog, rechecks each
//! review without deleting anything, and counts every block by reason so each
//! can be sorted into a real risk or a false alarm (docs/indexing-rules.md,
//! "What counts as a real risk"). Run with `just library-sweep`.
//!
//! Reads the roots from `PA_SWEEP_ROOTS` (a roots.json) or the app's own
//! roots.json, never writes to it, and writes one JSON line per project and
//! scope to `PA_SWEEP_OUT`. The output names real projects: keep it local.
use catalog::Catalog;
use model::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

fn roots_file() -> PathBuf {
    std::env::var_os("PA_SWEEP_ROOTS")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|b| PathBuf::from(b).join("com.echozed.projectarium/roots.json"))
        })
        .expect("PA_SWEEP_ROOTS or LOCALAPPDATA")
}

/// One reason per block, without the project path or the item path.
fn reason(text: &str, project: &Path) -> String {
    let text = text.replace(&project.display().to_string(), "");
    let text = text.trim_start_matches([':', ' ']);
    if let Some((_, why)) = text.split_once(" cannot be cleaned as a whole — ") {
        return format!("whole folder: {why}");
    }
    let text = text.rsplit_once(" — ").map_or(text, |(_, why)| why);
    let text = match text.split_once(": ") {
        Some((_, why)) if why.starts_with(char::is_uppercase) => why,
        _ => text,
    };
    text.split(" at ").next().unwrap_or(text).trim().to_string()
}

#[test]
#[ignore]
fn library_sweep() {
    let out = std::env::var_os("PA_SWEEP_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../target/library-sweep.jsonl"));
    let roots: Vec<Root> =
        serde_json::from_slice(&std::fs::read(roots_file()).expect("roots.json")).unwrap();
    let home = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let cat = Catalog::at(home.path().join("state")).unwrap();
    for root in &roots {
        if root.single {
            cat.add_project(root.path.clone()).unwrap();
        } else {
            cat.add(root.path.clone(), root.folders, root.nested)
                .unwrap();
        }
    }
    let started = std::time::Instant::now();
    cat.scan(None, false, &|_| {}).unwrap();
    let projects = cat.search(Query::default()).unwrap();
    eprintln!("scan {:?}, {} projects", started.elapsed(), projects.len());
    let only = std::env::var("PA_SWEEP_ONLY")
        .ok()
        .map(|o| o.to_lowercase());
    let mut file = std::fs::File::create(&out).unwrap();
    let mut blocks: BTreeMap<(String, String), BTreeSet<PathBuf>> = BTreeMap::new();
    let mut totals: BTreeMap<String, (u64, usize, usize)> = BTreeMap::new();
    for p in &projects {
        let path = &p.candidate.path;
        if only
            .as_ref()
            .is_some_and(|o| !path.display().to_string().to_lowercase().contains(o))
        {
            continue;
        }
        for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
            let label = format!("{mode:?}");
            let started = std::time::Instant::now();
            let mut row = serde_json::json!({"path": path, "mode": label});
            let mut reasons = vec![];
            match cat.cleanup_options(vec![p.candidate.id.clone()], mode) {
                Err(e) => {
                    reasons.push(format!("error: {e}"));
                    row["error"] = e.to_string().into();
                }
                Ok(o) => {
                    let bytes: u64 = o.entries.iter().map(|e| e.bytes).sum();
                    let total = totals.entry(label.clone()).or_default();
                    total.0 += bytes;
                    if o.entries.is_empty() {
                        total.2 += 1
                    } else {
                        total.1 += 1
                    }
                    let ids: Vec<_> = o.entries.iter().map(|e| e.id.clone()).collect();
                    let recheck = if ids.is_empty() {
                        "none".to_string()
                    } else {
                        match cat.review_cleanup(o.operation_id.clone(), ids) {
                            Ok(_) => "ok".into(),
                            Err(e) => {
                                reasons.push(format!("recheck: {e}"));
                                format!("ERR {e}")
                            }
                        }
                    };
                    reasons.extend(
                        o.warnings
                            .iter()
                            .chain(&o.exclusions)
                            .map(|s| reason(s, path)),
                    );
                    row["bytes"] = bytes.into();
                    row["entries"] = o
                        .entries
                        .iter()
                        .map(|e| {
                            serde_json::json!({
                        "rel": e.source.strip_prefix(path).unwrap_or(&e.source),
                        "bytes": e.bytes, "dir": e.directory, "reason": e.reason})
                        })
                        .collect();
                    row["exclusions"] = o.exclusions.into();
                    row["warnings"] = o.warnings.into();
                    row["recheck"] = recheck.into();
                }
            }
            row["ms"] = (started.elapsed().as_millis() as u64).into();
            for r in reasons {
                blocks
                    .entry((label.clone(), r))
                    .or_default()
                    .insert(path.clone());
            }
            writeln!(file, "{row}").unwrap();
        }
    }
    for (mode, (bytes, offering, none)) in &totals {
        println!(
            "{mode}: {:.2} GiB offered, {offering} projects offering, {none} offering nothing",
            *bytes as f64 / (1u64 << 30) as f64
        );
    }
    let mut ranked: Vec<_> = blocks.into_iter().collect();
    ranked.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for ((mode, why), paths) in ranked {
        println!("{:4} {mode:9} {why}", paths.len());
    }
}
