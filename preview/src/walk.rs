use model::*;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(PartialEq, Eq)]
pub enum Entry {
    Directory,
    File(u64),
    Repository,
    Shared,
    Block(&'static str),
}

#[cfg(windows)]
fn links(path: &Path, _meta: &fs::Metadata) -> u32 {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let Ok(handle) = fs::OpenOptions::new()
        // Test read permission and sharing without reading payload bytes.
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    else {
        return 0;
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the open file owns a live handle, info is valid writable storage.
    let ok = unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut info) };
    if ok != 0 && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        info.nNumberOfLinks
    } else {
        0
    }
}
#[cfg(unix)]
fn links(_path: &Path, meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::MetadataExt;
    u32::from(meta.nlink() == 1 && meta.mode() & 0o444 != 0)
}
#[cfg(not(any(unix, windows)))]
fn links(_path: &Path, _meta: &fs::Metadata) -> u32 {
    0
}

pub fn walk(dir: &Path) -> Res<BTreeMap<String, Entry>> {
    walk_cancelable(dir, &|| false)
}

pub fn walk_cancelable(dir: &Path, canceled: &dyn Fn() -> bool) -> Res<BTreeMap<String, Entry>> {
    let shared = SharedPaths::configured();
    if shared.contains(dir) {
        return Err("Checkout lies inside configured cache storage".into());
    }
    let mut linked_files = BTreeMap::new();
    let mut tree = BTreeMap::new();
    let mut pending = vec![(String::new(), 0)];
    let mut total = 0;
    let mut path_bytes = 0;
    while let Some((prefix, depth)) = pending.pop() {
        if canceled() {
            return Err("Size check canceled".into());
        }
        if depth > 128 {
            return Err("Directory depth exceeds inspection limit".into());
        }
        let parent = dir.join(&prefix);
        let access = || format!("Cannot inspect directory {prefix}");
        if !fs::symlink_metadata(&parent).is_ok_and(|m| m.is_dir() && !linked(&m)) {
            return Err(access());
        }
        let mut entries = Vec::new();
        for result in fs::read_dir(&parent).map_err(|_| access())? {
            if canceled() {
                return Err("Size check canceled".into());
            }
            let name = result
                .map_err(|_| access())?
                .file_name()
                .into_string()
                .map_err(|_| "Unsupported path encoding")?;
            total += 1;
            path_bytes += prefix.len() + name.len() + 1;
            if total > super::LIMIT || path_bytes > 16 * 1024 * 1024 {
                return Err("Directory entries exceed inspection limit".into());
            }
            entries.push(name);
        }
        if !prefix.is_empty()
            && (entries.iter().any(|name| name.eq_ignore_ascii_case(".git"))
                || ["HEAD", "objects", "refs"]
                    .iter()
                    .all(|marker| entries.iter().any(|name| name == marker)))
        {
            tree.insert(prefix, Entry::Repository);
            continue;
        }
        for name in entries {
            if canceled() {
                return Err("Size check canceled".into());
            }
            if name.eq_ignore_ascii_case(".git") {
                continue;
            }
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let path = dir.join(&relative);
            if locations::sensitive(&path) || locations::inventory_only(&path) {
                tree.insert(relative, Entry::Block("Protected location"));
                continue;
            }
            let entry = match fs::symlink_metadata(&path) {
                Err(_) => Entry::Block("Inaccessible metadata"),
                Ok(m) if linked(&m) => Entry::Block("Symbolic link, junction or reparse point"),
                Ok(m)
                    if m.is_dir()
                        && (shared.contains(&path)
                            || matches!(
                                path.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_ascii_lowercase()
                                    .as_str(),
                                "vendor"
                                    | ".pnpm-store"
                                    | ".yarn"
                                    | ".npm"
                                    | "cargo_home"
                                    | ".cargo"
                            )) =>
                {
                    Entry::Shared
                }
                Ok(m) if m.is_dir() => {
                    pending.push((relative.clone(), depth + 1));
                    Entry::Directory
                }
                Ok(m) if !m.is_file() => Entry::Block("Special file"),
                Ok(m) => match links(&path, &m) {
                    1 => Entry::File(m.len()),
                    count if count > 1 && relative.starts_with("target/") => {
                        let (total, names) = linked_files
                            .entry(identity(&path)?)
                            .or_insert((count, Vec::new()));
                        if *total != count {
                            return Err("Link count changed during inspection".into());
                        }
                        names.push(relative.clone());
                        Entry::File(m.len())
                    }
                    _ => Entry::Block("Hard link, locked or inaccessible file"),
                },
            };
            tree.insert(relative, entry);
        }
    }
    for (total, names) in linked_files.into_values() {
        if names.len() != total as usize {
            for name in names {
                tree.insert(name, Entry::Block("Hard link outside target"));
            }
        }
    }
    Ok(tree)
}
