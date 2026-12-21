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
    // Any accepted item that is already gone is done (PA-I72).
    for entry in entries {
        if missing(cat, entry).unwrap_or(false) {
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
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            check_keep(parent)?;
            Ok(true)
        }
        _ => Err(CHANGED.into()),
    }
}

pub(super) fn receipt(cat: &Catalog, mut entry: CleanupEntry) -> Res<ReceiptItem> {
    if !missing(cat, &entry)? {
        return Err(CHANGED.into());
    }
    entry.destination.clear();
    Ok(ReceiptItem {
        entry,
        status: "already_absent".into(),
        message: "Already gone. Nothing to do.".into(),
        deleted_bytes: 0,
        reclaimed_bytes: 0,
    })
}
