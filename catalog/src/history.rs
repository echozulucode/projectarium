//! Read completed local ledgers. Receipt paths are display evidence, never navigation targets.
use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, io::Read};

#[derive(Serialize, Default)]
pub struct CleanupHistory {
    pub moves: Vec<CleanupMove>,
    /// Permanent cleanups. Shown for the record; nothing can be reopened.
    pub deletions: Vec<CleanupDeletion>,
    pub incomplete: usize,
}

#[derive(Serialize)]
pub struct CleanupDeletion {
    pub operation_id: String,
    pub finished: i64,
    pub id: String,
    pub source: PathBuf,
    pub directory: bool,
    pub bytes: u64,
    pub reclaimed: u64,
    /// In the Recycle Bin rather than deleted (PA-8.4).
    pub recycled: bool,
}

#[derive(Deserialize)]
struct DeletedEntry {
    id: String,
    source: PathBuf,
    #[serde(default)]
    directory: bool,
}

#[derive(Deserialize)]
struct DeletedRow {
    entry: DeletedEntry,
    status: String,
    deleted_bytes: u64,
    reclaimed_bytes: u64,
}

#[derive(Deserialize)]
struct DeletedSummary {
    version: u32,
    operation_id: String,
    receipt_path: PathBuf,
    finished: i64,
    permanent: bool,
    items: Vec<DeletedRow>,
}

#[derive(Deserialize, Serialize, PartialEq)]
pub struct MovedEntry {
    id: String,
    source: PathBuf,
    destination: PathBuf,
    bytes: u64,
    #[serde(default)]
    directory: bool,
    #[serde(default)]
    object_id: String,
}

#[derive(Deserialize, PartialEq)]
struct ResultRow {
    entry: MovedEntry,
    status: String,
}

#[derive(Deserialize)]
struct Plan {
    version: u32,
    operation_id: String,
    entries: Vec<MovedEntry>,
}

#[derive(Deserialize)]
struct Summary {
    version: u32,
    operation_id: String,
    receipt_path: PathBuf,
    finished: i64,
    items: Vec<ResultRow>,
}

#[derive(Serialize)]
pub struct CleanupMove {
    pub operation_id: String,
    pub finished: i64,
    #[serde(flatten)]
    entry: MovedEntry,
    pub available: bool,
}

fn valid(s: &str) -> bool {
    uuid::Uuid::parse_str(s).is_ok_and(|id| id.simple().to_string() == s)
}

#[cfg(not(windows))]
fn matches_object(_: &Path, _: &MovedEntry) -> bool {
    false
}

#[cfg(windows)]
fn matches_object(path: &Path, entry: &MovedEntry) -> bool {
    !entry.object_id.is_empty()
        && !entry.object_id.starts_with("path-")
        && fs::symlink_metadata(path).is_ok_and(|m| {
            !linked(&m)
                && if entry.directory {
                    m.is_dir()
                } else {
                    m.is_file()
                }
        })
        && quarantine::checked_member(path, entry.directory).is_ok_and(|(_file, links)| {
            (entry.directory || links == 1) && identity(path).is_ok_and(|id| id == entry.object_id)
        })
}

impl Catalog {
    /// Read the summary line of a permanent cleanup ledger. Rows are display
    /// evidence only; no path from a ledger is ever opened.
    fn completed_deletions(&self, op: &str) -> Res<Vec<CleanupDeletion>> {
        if !valid(op) {
            return Err("Invalid cleanup operation".into());
        }
        let base = self.home.join(format!("cleanup-{op}"));
        checked_directory(&base)?;
        const LIMIT: u64 = 32 * 1024 * 1024;
        let mut bytes = Vec::new();
        source::open_file(&base, "receipt.jsonl")?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        let invalid = "Incomplete or inconsistent cleanup receipt";
        if bytes.len() as u64 > LIMIT {
            return Err(invalid.into());
        }
        let text = std::str::from_utf8(&bytes).map_err(err)?;
        let summary: DeletedSummary =
            serde_json::from_str(text.lines().next_back().ok_or(invalid)?).map_err(err)?;
        if summary.version != 1
            || !summary.permanent
            || summary.operation_id != op
            || summary.receipt_path != base.join("receipt.jsonl")
        {
            return Err(invalid.into());
        }
        Ok(summary
            .items
            .into_iter()
            .filter(|row| matches!(row.status.as_str(), "deleted" | "partial" | "recycled"))
            .map(|row| CleanupDeletion {
                operation_id: op.into(),
                finished: summary.finished,
                id: row.entry.id,
                source: row.entry.source,
                directory: row.entry.directory,
                bytes: row.deleted_bytes,
                reclaimed: row.reclaimed_bytes,
                recycled: row.status == "recycled",
            })
            .collect())
    }

    fn completed_moves(&self, op: &str) -> Res<Vec<CleanupMove>> {
        if !valid(op) {
            return Err("Invalid cleanup operation".into());
        }
        let base = self.home.join(format!("quarantine-{op}"));
        checked_directory(&base)?;
        let _pin = quarantine::lock_directory(&base)?;
        const LIMIT: u64 = 32 * 1024 * 1024;
        let mut bytes = Vec::new();
        source::open_file(&base, "receipt.jsonl")?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        let invalid = "Incomplete or inconsistent cleanup receipt";
        if bytes.len() as u64 > LIMIT {
            return Err(invalid.into());
        }
        let mut lines = std::str::from_utf8(&bytes).map_err(err)?.lines();
        let plan: Plan = serde_json::from_str(lines.next().ok_or(invalid)?).map_err(err)?;
        let summary: Summary =
            serde_json::from_str(lines.next_back().ok_or(invalid)?).map_err(err)?;
        if plan.version != 1
            || summary.version != 1
            || plan.operation_id != op
            || summary.operation_id != op
            || summary.receipt_path != base.join("receipt.jsonl")
            || plan.entries.len() != summary.items.len()
        {
            return Err(invalid.into());
        }
        let mut seen = HashSet::new();
        let mut moves = Vec::new();
        for (entry, result) in plan.entries.into_iter().zip(summary.items) {
            let recorded: ResultRow =
                serde_json::from_str(lines.next().ok_or(invalid)?).map_err(err)?;
            if recorded != result
                || result.entry != entry
                || !valid(&entry.id)
                || !seen.insert(entry.id.clone())
                || !entry.source.is_absolute()
            {
                return Err(invalid.into());
            }
            let path = base.join(format!("{}.quarantined", entry.id));
            if path != entry.destination {
                return Err(invalid.into());
            }
            if result.status == "quarantined" {
                moves.push(CleanupMove {
                    operation_id: op.into(),
                    finished: summary.finished,
                    available: matches_object(&path, &entry),
                    entry,
                });
            }
        }
        if lines.next().is_some() {
            return Err(invalid.into());
        }
        Ok(moves)
    }

    pub fn cleanup_history(&self) -> Res<CleanupHistory> {
        let _pin = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let mut history = CleanupHistory::default();
        for item in fs::read_dir(&self.home).map_err(err)? {
            let name = item.map_err(err)?.file_name();
            if let Some(op) = name
                .to_str()
                .and_then(|s| s.strip_prefix("quarantine-"))
                .filter(|s| valid(s))
            {
                match self.completed_moves(op) {
                    Ok(rows) => history.moves.extend(rows),
                    Err(_) => history.incomplete += 1,
                }
            } else if let Some(op) = name
                .to_str()
                .and_then(|s| s.strip_prefix("cleanup-"))
                .filter(|s| valid(s))
            {
                match self.completed_deletions(op) {
                    Ok(rows) => history.deletions.extend(rows),
                    Err(_) => history.incomplete += 1,
                }
            }
        }
        history.moves.sort_by_key(|m| std::cmp::Reverse(m.finished));
        history
            .deletions
            .sort_by_key(|d| std::cmp::Reverse(d.finished));
        Ok(history)
    }

    pub fn cleanup_folder(&self, op: &str, id: &str, object_id: &str) -> Res<PathBuf> {
        let _pin = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let row = self
            .completed_moves(op)?
            .into_iter()
            .find(|m| m.entry.id == id && m.entry.object_id == object_id && m.available)
            .ok_or("Cannot verify the moved item. It may have been replaced or moved.")?;
        let base = self.home.join(format!("quarantine-{op}"));
        let path = base.join(format!("{id}.quarantined"));
        let _operation = quarantine::lock_directory(&base)?;
        checked_directory(&base)?;
        if !matches_object(&path, &row.entry) {
            return Err("Moved item changed".into());
        }
        Ok(if row.entry.directory { path } else { base })
    }
}
