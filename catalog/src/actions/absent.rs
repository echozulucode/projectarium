//! A confirmed generated directory may have vanished independently. This is
//! only a zero-byte outcome. It never grants access to any remaining entry.
use super::*;

pub(super) fn split(
    cat: &Catalog,
    p: &Pending,
    selected: &[String],
    risky: &[String],
) -> Res<Vec<CleanupEntry>> {
    let chosen: HashSet<_> = selected.iter().collect();
    let entries: Vec<_> = p
        .plan
        .entries
        .iter()
        .filter(|e| chosen.contains(&e.id))
        .collect();
    if chosen.is_empty()
        || chosen.len() > MAX_FILES
        || chosen.len() != selected.len()
        || entries.len() != chosen.len()
    {
        return Err(format!(
            "Select 1–{MAX_FILES} distinct items from this draft"
        ));
    }
    let expected: HashSet<_> = entries
        .iter()
        .filter(|e| !e.recommended)
        .map(|e| &e.id)
        .collect();
    if expected.len() != risky.len() || expected != risky.iter().collect() {
        return Err("Confirm the items the app couldn't verify".into());
    }
    let mut absent = vec![];
    for entry in entries {
        if !entry.directory || !entry.recommended || entry.recycle {
            continue;
        }
        let report = p.reports.get(&entry.checkout_id).ok_or(CHANGED)?;
        // Require the original reviewed folder classification even when a
        // restored display row has no process-local tree.
        if !report.inspection.items.iter().any(|i| {
            matches!(i.group.as_str(), "artifact" | "environment")
                && i.decision == "review"
                && report.path.join(&i.path) == entry.source
        }) {
            return Err(CHANGED.into());
        }
        if missing(cat, entry)? {
            absent.push(entry.clone());
        }
    }
    Ok(absent)
}

fn missing(cat: &Catalog, entry: &CleanupEntry) -> Res<bool> {
    let root = cat.folder(&entry.checkout_id).map_err(|_| CHANGED)?;
    let relative = entry.source.strip_prefix(&root).map_err(|_| CHANGED)?;
    if relative.as_os_str().is_empty()
        || !relative
            .components()
            .all(|p| matches!(p, std::path::Component::Normal(_)))
        || relative.as_os_str().to_string_lossy().contains(':')
        || locations::protected_for_cleanup(&entry.source)
    {
        return Err(CHANGED.into());
    }
    // Pin every ancestor first. A missing parent, junction, stale checkout or
    // inaccessible directory is never evidence that only the leaf disappeared.
    let parent = entry.source.parent().ok_or(CHANGED)?;
    let _chain = quarantine::lock_directory(parent).map_err(|_| CHANGED)?;
    if identity(&root).as_ref() != Ok(&entry.checkout_id) {
        return Err(CHANGED.into());
    }
    match fs::symlink_metadata(&entry.source) {
        Ok(m) if m.is_dir() && !linked(&m) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            check_keep(parent)?;
            Ok(true)
        }
        _ => Err(CHANGED.into()),
    }
}

pub(super) fn receipt(cat: &Catalog, mut entry: CleanupEntry) -> Res<ReceiptItem> {
    if !entry.recommended || !entry.directory || entry.recycle || !missing(cat, &entry)? {
        return Err(CHANGED.into());
    }
    entry.destination.clear();
    Ok(ReceiptItem {
        entry,
        status: "already_absent".into(),
        message: "Folder was already absent. Nothing was removed.".into(),
        deleted_bytes: 0,
        reclaimed_bytes: 0,
    })
}
