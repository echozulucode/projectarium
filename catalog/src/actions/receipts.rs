//! Saved display estimates after a cleanup (PA-I66). A receipt lowers the
//! saved Clean estimate and the saved Clean and Deep clean review rows once,
//! by identity, and marks its projects pending so the next scheduled or
//! explicit pass measures them again. Nothing is measured here.
//!
//! - Completed (`deleted`, `recycled`, `quarantined`) and `already_absent`
//!   entries leave both modes' saved rows, together with any saved entry
//!   inside them, so overlapping scopes are not counted twice.
//! - The Clean estimate (`output`) drops by the reviewed bytes of completed
//!   or absent whole generated folders, never below zero.
//! - Failed, skipped, partial and unselected entries keep their bytes.
//! - Updated rows keep their original measurement time and lose their reuse
//!   stamps, so they only ever serve as display totals until measured again.
//!   They grant nothing: every action still inspects live evidence.
//! - The operation is recorded per project; a repeated receipt is ignored.
use super::*;

/// Analysis kind holding the operation ids already applied to a project.
const APPLIED: &str = "receipts";
const KEEP: usize = 64;
/// Stamp prefix of a saved Clean estimate lowered from a receipt.
const DERIVED: &str = "receipt:";

fn finished(status: &str) -> bool {
    matches!(
        status,
        "deleted" | "recycled" | "quarantined" | "already_absent"
    )
}

/// Comparable identity for a path below a checkout: case-insensitive, one
/// separator, no verbatim prefix and no trailing separator.
pub(super) fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    text.trim_end_matches('/').to_lowercase()
}

/// True when `key` is one of `done` or lies inside one of them.
pub(super) fn covered(done: &[String], key: &str) -> bool {
    done.iter().any(|d| {
        key == d
            || key
                .strip_prefix(d.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

impl Catalog {
    /// Lower saved display estimates from a cleanup receipt once and mark its
    /// projects pending. Returns false when this receipt was already applied
    /// to every project in it. Display only; never authorizes an action.
    pub fn apply_receipt(&self, receipt: &ActionReceipt) -> Res<bool> {
        let mut by_checkout: BTreeMap<&str, Vec<&ReceiptItem>> = BTreeMap::new();
        for item in &receipt.items {
            by_checkout
                .entry(item.entry.checkout_id.as_str())
                .or_default()
                .push(item);
        }
        let mut applied = false;
        let mut marked = vec![];
        for (id, items) in by_checkout {
            let mut seen: Vec<String> = index::cache_get(&self.db, id, APPLIED)?
                .and_then(|s| serde_json::from_str(&s.value).ok())
                .unwrap_or_default();
            if seen.contains(&receipt.operation_id) {
                continue;
            }
            let done: Vec<&CleanupEntry> = items
                .iter()
                .filter(|i| finished(&i.status))
                .map(|i| &i.entry)
                .collect();
            if !done.is_empty() {
                self.settle_output(id, &done)?;
                let keys: Vec<String> = done.iter().map(|e| path_key(&e.source)).collect();
                for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
                    inventory::settle_row(&self.db, id, mode, &keys)?;
                }
                self.actions.3.forget(id);
            }
            seen.push(receipt.operation_id.clone());
            let skip = seen.len().saturating_sub(KEEP);
            seen.drain(..skip);
            index::cache_put(
                &self.db,
                id,
                APPLIED,
                &index::Cached {
                    stamp: String::new(),
                    measured: receipt.finished,
                    ms: 0,
                    value: serde_json::to_string(&seen).map_err(err)?,
                },
            )?;
            applied = true;
            marked.push(id.to_owned());
        }
        self.mark_pending(&marked, "cleanup")?;
        Ok(applied)
    }

    fn settle_output(&self, id: &str, done: &[&CleanupEntry]) -> Res<()> {
        let Some(mut saved) = index::cache_get(&self.db, id, "output")? else {
            return Ok(());
        };
        let Ok(bytes) = serde_json::from_str::<u64>(&saved.value) else {
            return Ok(());
        };
        // Only whole generated folders are part of the Clean estimate.
        let removed = done
            .iter()
            .filter(|e| e.recommended && e.directory)
            .fold(0u64, |sum, e| sum.saturating_add(e.bytes));
        if removed == 0 {
            return Ok(());
        }
        saved.value = serde_json::to_string(&bytes.saturating_sub(removed)).map_err(err)?;
        // The remaining estimate is as of this receipt, so the display can tell
        // it apart from a value saved before the cleanup.
        saved.measured = saved.measured.max(index::now());
        // A derived value never matches a live stamp, so any request for
        // sizes measures again instead of reusing it as a measurement.
        if !saved.stamp.starts_with(DERIVED) {
            saved.stamp = format!("{DERIVED}{}", saved.stamp);
        }
        index::cache_put(&self.db, id, "output", &saved)
    }
}
