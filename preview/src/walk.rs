use model::*;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(PartialEq, Eq)]
pub enum Entry {
    Directory,
    File(u64),
    Repository,
    Shared,
    Block(&'static str),
    /// A Python virtual or conda environment: one disposable unit. Only its
    /// apparent size is read; nothing inside is listed or opened.
    Environment(u64),
}

/// A Python virtual environment (`pyvenv.cfg`, written by venv and
/// virtualenv) or a conda environment (`conda-meta/history`). Metadata only.
pub fn environment_marker(dir: &Path) -> bool {
    let plain = |p: &Path, dir: bool| {
        fs::symlink_metadata(p)
            .is_ok_and(|m| !linked(&m) && if dir { m.is_dir() } else { m.is_file() })
    };
    plain(&dir.join("pyvenv.cfg"), false)
        || (plain(&dir.join("conda-meta"), true)
            && plain(&dir.join("conda-meta").join("history"), false))
}

/// A folder deleted as one unit: a Python environment or Unity's package
/// cache. Recognized by markers, never by name alone.
pub fn disposable(dir: &Path) -> bool {
    environment_marker(dir) || unity_package_cache(dir) || next_build(dir) || dependency_folder(dir)
}

/// `node_modules` beside `package.json` or `pnpm-workspace.yaml` (npm,
/// Yarn or pnpm reinstall it), or `target` beside `Cargo.toml` (Cargo
/// rebuilds it). Deleted as one folder; links inside are removed as links.
pub fn dependency_folder(dir: &Path) -> bool {
    let Some(parent) = dir.parent() else {
        return false;
    };
    match dir.file_name().and_then(|n| n.to_str()) {
        Some("node_modules") => {
            has(parent, "package.json", false) || has(parent, "pnpm-workspace.yaml", false)
        }
        Some("target") => has(parent, "Cargo.toml", false),
        _ => false,
    }
}

/// Next.js build output (`.next`, with its `cache`) beside a Next.js
/// project: `package.json` plus a `next.config.*` file or a `next`
/// dependency. `next build` or `next dev` recreates it.
pub fn next_build(dir: &Path) -> bool {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    // A second build folder set with distDir (such as .next-prod) needs
    // Next's own build files as well as the .next- name.
    let named = name == ".next"
        || ((name.starts_with(".next-") || name.starts_with(".next_"))
            && (has(dir, "BUILD_ID", false)
                || has(dir, "build-manifest.json", false)
                || has(dir, "trace", false)
                || (has(dir, "dev", true)
                    && fs::read_dir(dir).is_ok_and(|e| e.take(2).count() == 1))));
    named
        && dir.parent().is_some_and(|project| {
            has(project, "package.json", false)
                && (["js", "mjs", "cjs", "ts", "mts"]
                    .iter()
                    .any(|e| has(project, &format!("next.config.{e}"), false))
                    || fs::read(project.join("package.json")).is_ok_and(|b| {
                        b.len() < 1 << 20 && String::from_utf8_lossy(&b).contains("\"next\"")
                    }))
        })
}

/// Apparent bytes below an environment, never following a link. Any link,
/// reparse point or unreadable folder makes the size unknown.
fn environment_bytes(dir: &Path, canceled: &dyn Fn() -> bool) -> Res<u64> {
    let mut bytes = 0u64;
    let mut pending = vec![dir.to_path_buf()];
    let mut count = 0usize;
    while let Some(next) = pending.pop() {
        if canceled() {
            return Err("Size check canceled".into());
        }
        for entry in fs::read_dir(&next).map_err(|_| "Cannot read environment folder")? {
            let entry = entry.map_err(|_| "Cannot read environment folder")?;
            count += 1;
            if count > 2_000_000 {
                return Err("Environment exceeds inspection limit".into());
            }
            let m =
                fs::symlink_metadata(entry.path()).map_err(|_| "Inaccessible environment entry")?;
            if m.file_type().is_symlink() && !locations::placeholder(&m) {
                // A junction or symbolic link: removed as a link, never entered.
                continue;
            }
            if entry.file_name().eq_ignore_ascii_case(".git") {
                return Err("Nested repository inside the folder".into());
            }
            if linked(&m) {
                return Err("Link or cloud placeholder inside environment".into());
            }
            if m.is_dir() {
                pending.push(entry.path());
            } else {
                bytes = bytes.checked_add(m.len()).ok_or("Size overflow")?;
            }
        }
    }
    Ok(bytes)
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

enum Checked {
    Entry(Entry),
    /// A regular file with more than one name: link count and size.
    Linked(u32, u64),
}

/// One file found in a listing: the same rules as for every other entry.
fn check_file(path: &Path) -> Checked {
    Checked::Entry(match fs::symlink_metadata(path) {
        Err(_) => Entry::Block("Inaccessible metadata"),
        Ok(m) if linked(&m) => Entry::Block("Symbolic link, junction or reparse point"),
        Ok(m) if m.is_dir() => Entry::Block("Changed during inspection"),
        Ok(m) if !m.is_file() => Entry::Block("Special file"),
        Ok(m) => match links(path, &m) {
            1 => Entry::File(m.len()),
            count if count > 1 => return Checked::Linked(count, m.len()),
            _ => Entry::Block("Hard link, locked or inaccessible file"),
        },
    })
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
    let mut deferred: Vec<(String, std::path::PathBuf)> = Vec::new();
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
        let mut folders = std::collections::HashSet::new();
        for result in fs::read_dir(&parent).map_err(|_| access())? {
            if canceled() {
                return Err("Size check canceled".into());
            }
            let entry = result.map_err(|_| access())?;
            // From the listing itself: a plain folder is walked here, and
            // everything else is checked below, in parallel.
            let folder = entry.file_type().is_ok_and(|t| t.is_dir());
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Unsupported path encoding")?;
            if folder {
                folders.insert(name.clone());
            }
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
        if !prefix.is_empty()
            && ((entries.iter().any(|n| {
                n.eq_ignore_ascii_case("pyvenv.cfg") || n.eq_ignore_ascii_case("conda-meta")
            }) && environment_marker(&parent))
                || unity_package_cache(&parent)
                || next_build(&parent)
                || dependency_folder(&parent))
        {
            let entry = match environment_bytes(&parent, canceled) {
                Ok(bytes) => Entry::Environment(bytes),
                Err(e) if e.contains("canceled") => return Err(e),
                Err(e) if e.contains("placeholder") => {
                    Entry::Block("Contains online-only cloud files, which are never deleted")
                }
                Err(e) if e.contains("Nested repository") => {
                    Entry::Block("Contains a Git repository, which is never deleted")
                }
                Err(_) => Entry::Block("Contains a folder that cannot be read"),
            };
            tree.insert(prefix, entry);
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
            if !folders.contains(relative.rsplit('/').next().unwrap_or(&relative)) {
                tree.insert(relative.clone(), Entry::Block("Not checked"));
                deferred.push((relative, path));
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
    // Files: metadata and an open to test sharing and count hard links.
    // These dominate on large output folders, so they run on 8 threads,
    // in chunks so cancellation stays prompt.
    for chunk in deferred.chunks(4096) {
        if canceled() {
            return Err("Size check canceled".into());
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(
            (0..chunk.len())
                .map(|_| None)
                .collect::<Vec<Option<Checked>>>(),
        );
        std::thread::scope(|threads| {
            for _ in 0..8 {
                threads.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((_, path)) = chunk.get(i) else { break };
                    let checked = check_file(path);
                    if let Ok(mut r) = results.lock() {
                        r[i] = Some(checked);
                    }
                });
            }
        });
        let results = results
            .into_inner()
            .map_err(|_| "Inspection worker failed")?;
        for ((relative, path), checked) in chunk.iter().zip(results) {
            let entry = match checked.ok_or("Inspection worker failed")? {
                Checked::Entry(entry) => entry,
                Checked::Linked(count, len) if relative.starts_with("target/") => {
                    let (total, names) = linked_files
                        .entry(identity(path)?)
                        .or_insert((count, Vec::new()));
                    if *total != count {
                        return Err("Link count changed during inspection".into());
                    }
                    names.push(relative.clone());
                    Entry::File(len)
                }
                Checked::Linked(..) => Entry::Block("Hard link, locked or inaccessible file"),
            };
            tree.insert(relative.clone(), entry);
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

/// What a directory is to the fast size and change walks. Names and marker
/// files only; nothing is opened.
enum Kind {
    /// `.git`, a nested repository or a protected location: not entered.
    Skip,
    /// Regenerable output or an environment: sized as a whole.
    Output,
    Plain,
}

fn has(path: &Path, name: &str, dir: bool) -> bool {
    fs::symlink_metadata(path.join(name))
        .is_ok_and(|m| !linked(&m) && if dir { m.is_dir() } else { m.is_file() })
}

/// node_modules laid out by pnpm: its files are hard links into pnpm's
/// shared store and its packages are junctions, so deleting it frees
/// little space. Recognized by pnpm's own `.modules.yaml` and `.pnpm`.
pub fn pnpm_modules(dir: &Path) -> bool {
    dir.file_name().is_some_and(|n| n == "node_modules")
        && has(dir, ".modules.yaml", false)
        && has(dir, ".pnpm", true)
}

/// Unity keeps downloaded packages in `Library/PackageCache` and rebuilds
/// it from `Packages/manifest.json`.
pub fn unity_package_cache(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("PackageCache"))
        && dir.parent().is_some_and(|library| {
            library
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("Library"))
                && library.parent().is_some_and(|project| {
                    has(project, "ProjectSettings/ProjectVersion.txt", false)
                        && has(project, "Packages/manifest.json", false)
                })
        })
}

fn classify(path: &Path, name: &str) -> Kind {
    if name.eq_ignore_ascii_case(".git")
        || fs::symlink_metadata(path.join(".git")).is_ok()
        || locations::sensitive(path)
        || locations::inventory_only(path)
    {
        return Kind::Skip;
    }
    let parent = path.parent().unwrap_or(path);
    let output = match name {
        "target" => has(parent, "Cargo.toml", false),
        "node_modules" => {
            has(parent, "package.json", false) || has(parent, "pnpm-workspace.yaml", false)
        }
        _ => false,
    };
    if output
        || environment_marker(path)
        || (name.eq_ignore_ascii_case("PackageCache") && unity_package_cache(path))
        || (name.starts_with(".next") && next_build(path))
    {
        Kind::Output
    } else {
        Kind::Plain
    }
}

/// Apparent bytes below `dir`, from directory listings only (no file is
/// opened). Links and junctions are not followed and not counted.
fn listed_bytes(dir: &Path, canceled: &dyn Fn() -> bool) -> Res<u64> {
    let mut bytes = 0u64;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        if canceled() {
            return Err("Size check canceled".into());
        }
        let Ok(list) = fs::read_dir(&next) else {
            return Err("Cannot read an output folder".into());
        };
        for entry in list.flatten() {
            // On Windows this comes from the directory listing itself.
            let Ok(m) = entry.metadata() else { continue };
            if linked(&m) {
                continue;
            }
            if m.is_dir() {
                pending.push(entry.path());
            } else {
                bytes = bytes.saturating_add(m.len());
            }
        }
    }
    Ok(bytes)
}

/// Apparent size of every recognized output folder and environment in a
/// project, found from directory listings: Cargo `target`, `node_modules`,
/// Python environments and Unity's package cache. Source folders are listed
/// to find them; no file is opened or read.
pub fn output_bytes(dir: &Path, canceled: &dyn Fn() -> bool) -> Res<u64> {
    let mut bytes = 0u64;
    let mut pending = vec![(dir.to_path_buf(), 0usize)];
    while let Some((next, depth)) = pending.pop() {
        if canceled() {
            return Err("Size check canceled".into());
        }
        if depth > 32 {
            continue;
        }
        let Ok(list) = fs::read_dir(&next) else {
            if depth == 0 {
                return Err("Cannot read the project folder".into());
            }
            continue;
        };
        for entry in list.flatten() {
            let Ok(m) = entry.metadata() else { continue };
            if !m.is_dir() || linked(&m) {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name();
            match classify(&path, &name.to_string_lossy()) {
                Kind::Skip => {}
                Kind::Output => bytes = bytes.saturating_add(listed_bytes(&path, canceled)?),
                Kind::Plain => pending.push((path, depth + 1)),
            }
        }
    }
    Ok(bytes)
}

/// A summary of a project's own files for change detection: file count,
/// total size and newest modification time, from directory listings only.
/// Output folders, environments, `.git` and nested repositories are left
/// out, so a build does not count as activity.
pub fn source_summary(dir: &Path, canceled: &dyn Fn() -> bool) -> Res<String> {
    let (mut files, mut bytes, mut newest, mut dirs) = (0u64, 0u64, 0u128, 0u64);
    let mut pending = vec![(dir.to_path_buf(), 0usize)];
    while let Some((next, depth)) = pending.pop() {
        if canceled() {
            return Err("Change check canceled".into());
        }
        let Ok(list) = fs::read_dir(&next) else {
            continue;
        };
        dirs += 1;
        if dirs > 200_000 {
            return Err("Project too large for a change check".into());
        }
        for entry in list.flatten() {
            let Ok(m) = entry.metadata() else { continue };
            if linked(&m) {
                continue;
            }
            let time = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis());
            if m.is_dir() {
                // A folder's time moves when entries are added, removed or
                // renamed in it, which catches deletions. The parent's
                // listing can lag for folders, so read the folder itself.
                let path = entry.path();
                let time = fs::symlink_metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(time, |d| d.as_millis());
                newest = newest.max(time);
                if depth < 32 {
                    if let Kind::Plain = classify(&path, &entry.file_name().to_string_lossy()) {
                        pending.push((path, depth + 1));
                    }
                }
            } else {
                files += 1;
                bytes = bytes.saturating_add(m.len());
                newest = newest.max(time);
            }
        }
    }
    Ok(format!("{files}:{bytes}:{newest}"))
}
