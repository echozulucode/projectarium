use model::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
mod compiler;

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

/// A folder deleted as one unit. Recognized by markers, never by name alone.
pub fn disposable(dir: &Path) -> bool {
    tool_cache(dir)
        || environment_marker(dir)
        || unity_package_cache(dir)
        || next_build(dir)
        || dependency_folder(dir)
        || engine_build(dir).is_some()
}

// Reject mixed source and output roots, including in-source CMake builds.
// Only inspect direct names and types. Unknown entries fail closed.
fn output_layout(dir: &Path, folders: &[&str], files: &[&str]) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| {
        entries.all(|entry| {
            entry.is_ok_and(|e| {
                let name = e.file_name();
                let Some(name) = name.to_str() else {
                    return false;
                };
                e.file_type().is_ok_and(|t| {
                    (t.is_dir() && folders.contains(&name))
                        || (t.is_file() && files.contains(&name))
                })
            })
        })
    })
}

pub(super) fn engine_build(dir: &Path) -> Option<&'static str> {
    engine_cache(dir).or_else(|| compiler::output(dir).map(|(reason, _)| reason))
}

/// A Git checkout that a build or package tool fetched into generated
/// output (CMake `_deps`, Git dependencies): its `.git` is a folder and
/// names a remote to fetch it from again. A checkout without a remote, or
/// one whose `.git` is a file (a worktree or submodule), may hold the only
/// copy of someone's work and stays protected (PA-I72).
///
/// A repository with no commits at all (no branch, tag or packed ref, as
/// `cargo new` leaves inside a build tool's scratch project) has no history
/// to lose either.
pub fn refetchable(checkout: &Path) -> bool {
    let git = checkout.join(".git");
    let no_refs = || {
        !git.join("packed-refs").exists()
            && ["refs/heads", "refs/tags"]
                .iter()
                .all(|d| fs::read_dir(git.join(d)).is_ok_and(|mut e| e.next().is_none()))
    };
    has(checkout, ".git", true)
        && (fs::read(git.join("config"))
            .is_ok_and(|b| b.len() < 1 << 20 && String::from_utf8_lossy(&b).contains("[remote \""))
            || no_refs())
}

/// The `.git` folder of a [`refetchable`] checkout.
pub fn fetched_git(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        && dir.parent().is_some_and(refetchable)
}

/// The Cache Directory Tagging signature (<https://bford.info/cachedir/>).
const CACHEDIR_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// A cache folder its tool marked as recreatable (PA-I72): a valid
/// `CACHEDIR.TAG`, or one of the Python test and lint caches whose own
/// `.gitignore`, written by the tool, ignores everything (`*`). A user's
/// folder that only ignores itself does not qualify by that alone.
pub fn tool_cache(dir: &Path) -> bool {
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let read = |file: &str| -> Option<Vec<u8>> {
        has(dir, file, false).then_some(())?;
        let bytes = fs::read(dir.join(file)).ok()?;
        (bytes.len() <= 4096).then_some(bytes)
    };
    if read("CACHEDIR.TAG").is_some_and(|tag| tag.starts_with(CACHEDIR_SIGNATURE)) {
        return true;
    }
    matches!(
        name,
        ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".hypothesis"
    ) && read(".gitignore").is_some_and(|ignore| {
        String::from_utf8_lossy(&ignore)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .eq(["*"])
    })
}

fn engine_cache(dir: &Path) -> Option<&'static str> {
    let parent = dir.parent()?;
    match dir.file_name()?.to_str()? {
        // Godot rebuilds all of `.godot` on the next open, whatever the
        // editor version left in it (PA-I72).
        ".godot" if has(parent, "project.godot", false) => {
            Some("Godot import cache. Godot regenerates it when opening the project.")
        }
        // Any out-of-source CMake build tree, whatever its name or the
        // generator's extra folders (Visual Studio projects, `_deps`,
        // vcpkg output). An in-source build (CMakeLists.txt beside the
        // cache) is the source folder and never qualifies (PA-I72).
        _ if has(dir, "CMakeCache.txt", false)
            && has(dir, "CMakeFiles", true)
            && !has(dir, "CMakeLists.txt", false)
            && !has(dir, ".git", true)
            && !has(dir, ".git", false) =>
        {
            Some("CMake build tree. Configure and build the project again to regenerate it.")
        }
        _ => None,
    }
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
    let configured = |project: &Path| {
        ["js", "mjs", "cjs", "ts", "mts"]
            .iter()
            .any(|e| has(project, &format!("next.config.{e}"), false))
    };
    if matches!(name, "dist" | "build") || (!name.starts_with(".next") && name.ends_with("-build"))
    {
        return has(dir, "BUILD_ID", false)
            && has(dir, "build-manifest.json", false)
            && has(dir, "server", true)
            && dir
                .parent()
                .is_some_and(|p| has(p, "package.json", false) && configured(p))
            && output_layout(
                dir,
                &[
                    "server",
                    "static",
                    "cache",
                    "types",
                    "diagnostics",
                    "standalone",
                    "node_modules",
                    "dev",
                ],
                &[
                    "BUILD_ID",
                    "build-manifest.json",
                    "app-build-manifest.json",
                    "app-path-routes-manifest.json",
                    "export-marker.json",
                    "images-manifest.json",
                    "next-minimal-server.js.nft.json",
                    "next-server.js.nft.json",
                    "package.json",
                    "prerender-manifest.json",
                    "react-loadable-manifest.json",
                    "required-server-files.json",
                    "required-server-files.js",
                    "routes-manifest.json",
                    "trace",
                    "trace-build",
                    "turbopack",
                ],
            );
    }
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
                && (configured(project)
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
            // Windows includes non-following metadata in the listing. The
            // catalog independently verifies each member before offering it.
            let m = entry
                .metadata()
                .map_err(|_| "Inaccessible environment entry")?;
            let name = entry.file_name();
            if (name.eq_ignore_ascii_case(".git") && !refetchable(&next))
                || (name.eq_ignore_ascii_case("HEAD")
                    && !fetched_git(&next)
                    && discovery::repository_marker(&next)?)
            {
                return Err("Nested repository inside the folder".into());
            }
            if m.file_type().is_symlink() && !locations::placeholder(&m) {
                // A junction or symbolic link: removed as a link, never entered.
                continue;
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

/// Left in place, unlisted, when listing it would exceed the entry limit.
pub const TOO_LARGE: &str = "Too many files to review. Left in place.";

/// Walks the checkout. When the whole tree has more entries than one review
/// can hold, the folder with the most entries is left in place unlisted and
/// the walk runs again, rather than refusing the whole project (PA-I72).
pub fn walk(
    dir: &Path,
    sizes: &mut dyn FnMut(&str) -> Option<u64>,
) -> Res<BTreeMap<String, Entry>> {
    let mut skipped = BTreeSet::new();
    loop {
        let mut heaviest = BTreeMap::new();
        match walk_once(dir, sizes, &skipped, &mut heaviest) {
            Err(e) if e == OVER_LIMIT && skipped.len() < 8 => {
                // The deepest folder holding most of the entries, so an
                // ordinary parent such as `tools` keeps its other members.
                let most = heaviest.values().copied().max().ok_or(OVER_LIMIT)?;
                let (folder, _) = heaviest
                    .into_iter()
                    .filter(|(_, n)| *n * 10 >= most * 9)
                    .max_by_key(|(f, _)| f.matches('/').count())
                    .ok_or(OVER_LIMIT)?;
                skipped.insert(folder);
            }
            other => return other,
        }
    }
}

const OVER_LIMIT: &str = "Directory entries exceed inspection limit";

fn walk_once(
    dir: &Path,
    sizes: &mut dyn FnMut(&str) -> Option<u64>,
    skipped: &BTreeSet<String>,
    heaviest: &mut BTreeMap<String, usize>,
) -> Res<BTreeMap<String, Entry>> {
    let canceled = &|| false;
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
        // A manifest-backed package unit need not contribute any individual
        // package names to the source walker, even in a flat installation.
        if !prefix.is_empty() && dependency_folder(&parent) {
            if let Some(bytes) = sizes(&prefix) {
                tree.insert(prefix, Entry::Environment(bytes));
                continue;
            }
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
            // Count entries against each folder up to three levels deep.
            for (i, _) in prefix
                .match_indices('/')
                .take(2)
                .chain([(prefix.len(), "")])
            {
                if i > 0 {
                    *heaviest.entry(prefix[..i].to_owned()).or_default() += 1;
                }
            }
            if total > super::LIMIT || path_bytes > 16 * 1024 * 1024 {
                return Err(OVER_LIMIT.into());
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
                || engine_build(&parent).is_some()
                || dependency_folder(&parent)
                || tool_cache(&parent))
        {
            let size = if dependency_folder(&parent) {
                None
            } else {
                sizes(&prefix)
            };
            let entry = match size.map_or_else(|| environment_bytes(&parent, canceled), Ok) {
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
            if locations::protected_for_cleanup(&path) {
                tree.insert(relative, Entry::Block("Protected location"));
                continue;
            }
            if skipped.contains(&relative) {
                tree.insert(relative, Entry::Block(TOO_LARGE));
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
                            // Inside installed packages these names are
                            // package contents, not the user's caches.
                            || !prefix.split('/').any(|c| {
                                c.eq_ignore_ascii_case("node_modules")
                                    || c.eq_ignore_ascii_case("site-packages")
                            }) && matches!(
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
    /// Compiler layout validation already inspected every member.
    Compiler(u64),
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
        || next_build(path)
        || engine_cache(path).is_some()
    {
        Kind::Output
    } else if let Some((_, bytes)) = compiler::output(path) {
        Kind::Compiler(bytes)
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
                Kind::Compiler(total) => bytes = bytes.saturating_add(total),
                Kind::Plain => pending.push((path, depth + 1)),
            }
        }
    }
    Ok(bytes)
}

/// A summary of a project's own files for change detection: file count,
/// total size and newest modification time, from directory listings only.
/// Output folders, environments, `.git` and nested repositories are left
/// out, so a build does not count as activity. Large trees are listed by
/// several threads; the summary is the same in any order.
pub fn source_summary(dir: &Path, canceled: &dyn Fn() -> bool) -> Res<String> {
    let mut tally = Tally::default();
    let mut pending = vec![(dir.to_path_buf(), 0usize)];
    // Small projects in one thread; a big tree's remaining folders shared.
    while tally.dirs < 256 {
        let Some((next, depth)) = pending.pop() else {
            break;
        };
        if canceled() {
            return Err("Change check canceled".into());
        }
        tally.visit(&next, depth, &mut pending)?;
    }
    if !pending.is_empty() {
        tally = shared_summary(tally, pending, canceled)?;
    }
    // The catalog shares this stamp between activity and output estimates.
    // Preserve existing stamps for projects without compiler units.
    let Tally {
        files,
        bytes,
        newest,
        compiler_bytes,
        ..
    } = tally;
    let mut stamp = format!("{files}:{bytes}:{newest}");
    if let Some(total) = compiler_bytes {
        stamp.push_str(&format!(":compiler={total}"));
    }
    Ok(stamp)
}

const SUMMARY_DIRS: u64 = 200_000;

#[derive(Default)]
struct Tally {
    files: u64,
    bytes: u64,
    newest: u128,
    dirs: u64,
    compiler_bytes: Option<u64>,
}

impl Tally {
    fn merge(&mut self, other: Tally) {
        self.files += other.files;
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.newest = self.newest.max(other.newest);
        self.dirs += other.dirs;
        if let Some(total) = other.compiler_bytes {
            let sum = self.compiler_bytes.get_or_insert(0);
            *sum = sum.saturating_add(total);
        }
    }

    /// List one folder: count its files and queue its source folders.
    fn visit(
        &mut self,
        next: &Path,
        depth: usize,
        pending: &mut Vec<(std::path::PathBuf, usize)>,
    ) -> Res<()> {
        let Ok(list) = fs::read_dir(next) else {
            return Ok(());
        };
        self.dirs += 1;
        if self.dirs > SUMMARY_DIRS {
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
                self.newest = self.newest.max(time);
                // Startup compares the directory itself. Dependencies and
                // build caches are never source, even without a manifest.
                let name = entry.file_name();
                if [
                    "node_modules",
                    "target",
                    ".next",
                    ".vite",
                    ".pnpm-store",
                    ".gradle",
                    ".dart_tool",
                ]
                .iter()
                .any(|n| name.eq_ignore_ascii_case(n))
                {
                    continue;
                }
                if depth < 32 {
                    match classify(&path, &entry.file_name().to_string_lossy()) {
                        Kind::Plain => pending.push((path, depth + 1)),
                        Kind::Compiler(total) => {
                            let sum = self.compiler_bytes.get_or_insert(0);
                            *sum = sum.saturating_add(total);
                        }
                        Kind::Skip | Kind::Output => {}
                    }
                }
            } else {
                self.files += 1;
                self.bytes = self.bytes.saturating_add(m.len());
                self.newest = self.newest.max(time);
            }
        }
        Ok(())
    }
}

/// The rest of a big tree, listed by a few threads that share one stack of
/// folders. Every count is a sum or a maximum, so the order does not matter.
/// `canceled` is asked from the calling thread only.
fn shared_summary(
    first: Tally,
    pending: Vec<(std::path::PathBuf, usize)>,
    canceled: &dyn Fn() -> bool,
) -> Res<Tally> {
    use std::sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Condvar, Mutex,
    };
    struct Work {
        stack: Vec<(std::path::PathBuf, usize)>,
        busy: usize,
    }
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 4);
    let work = Mutex::new(Work {
        stack: pending,
        busy: 0,
    });
    let ready = Condvar::new();
    let dirs = AtomicU64::new(first.dirs);
    let stop = AtomicBool::new(false);
    let failure = Mutex::new(None::<String>);
    let total = Mutex::new(first);
    let fail = |e: String| {
        failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(e);
        stop.store(true, Ordering::Relaxed);
        ready.notify_all();
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut mine = Tally::default();
                let mut children = vec![];
                loop {
                    let next = {
                        let mut w = work.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if stop.load(Ordering::Relaxed) {
                                break None;
                            }
                            if let Some(next) = w.stack.pop() {
                                w.busy += 1;
                                break Some(next);
                            }
                            if w.busy == 0 {
                                break None;
                            }
                            w = ready.wait(w).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let Some((next, depth)) = next else {
                        ready.notify_all();
                        break;
                    };
                    let before = mine.dirs;
                    let result = mine.visit(&next, depth, &mut children);
                    let added = mine.dirs - before;
                    let seen = dirs.fetch_add(added, Ordering::Relaxed) + added;
                    match result {
                        Err(e) => fail(e),
                        Ok(()) if seen > SUMMARY_DIRS => {
                            fail("Project too large for a change check".into())
                        }
                        Ok(()) => {}
                    }
                    let mut w = work.lock().unwrap_or_else(|e| e.into_inner());
                    w.stack.append(&mut children);
                    w.busy -= 1;
                    drop(w);
                    ready.notify_all();
                }
                total.lock().unwrap_or_else(|e| e.into_inner()).merge(mine);
            });
        }
        // Watch for cancellation while the workers list folders.
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            {
                let w = work.lock().unwrap_or_else(|e| e.into_inner());
                if w.stack.is_empty() && w.busy == 0 {
                    break;
                }
            }
            if canceled() {
                fail("Change check canceled".into());
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });
    if let Some(e) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    Ok(total.into_inner().unwrap_or_else(|e| e.into_inner()))
}
