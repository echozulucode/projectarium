//! Narrow, local manager layouts. Manifest paths are lookup keys only.
//! Never execute an interpreter, package script, or package manager.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Tree {
    npm_lock: Option<[u8; 32]>,
    scratch: Option<Vec<String>>,
    pub id: String,
    pub bytes: u64,
    entries: BTreeMap<String, (String, std::time::SystemTime, Option<[u8; 32]>)>,
    /// Shared across draft copies. Paths and metadata only, never file contents.
    environment: Option<std::sync::Arc<Members>>,
}

impl Tree {
    pub(super) fn is_unit(&self) -> bool {
        self.environment.is_some()
    }
}

// Keys are produced by identical directory walks. Compare their exact spelling
// without reparsing every component at each ordered-map comparison.
type Members = BTreeMap<std::ffi::OsString, Member>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Member {
    directory: bool,
    link: bool,
    size: u64,
    modified: std::time::SystemTime,
    created: Option<std::time::SystemTime>,
}

impl Member {
    fn read(m: &fs::Metadata) -> Res<Self> {
        Ok(Self {
            directory: m.is_dir(),
            link: plain_link(m),
            size: m.len(),
            modified: m.modified().map_err(err)?,
            created: m.created().ok(),
        })
    }
}

// Generated trees often contain .gitignore files, vendored packages and
// media. Keep private data without applying the generic ignored-file policy.
fn private_member(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    preview::database_member(&name)
        || name.starts_with(".env")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("id_ecdsa")
        || name.starts_with("id_dsa")
        || matches!(
            name.as_str(),
            ".ssh"
                | ".npmrc"
                | ".pypirc"
                | ".netrc"
                | "credentials"
                | "credentials.json"
                | "secrets.json"
        )
        || matches!(
            name.rsplit_once('.').map(|(_, ext)| ext),
            Some(
                "pem"
                    | "key"
                    | "pfx"
                    | "p12"
                    | "kdbx"
                    | "db"
                    | "sqlite"
                    | "sqlite3"
                    | "sql"
                    | "db-wal"
                    | "sqlite-wal"
                    | "sqlite3-wal"
            )
        )
}

/// A junction or symbolic link (never a cloud placeholder). Inside a
/// disposable folder it is removed as a link; its target is never entered.
pub(super) fn plain_link(m: &fs::Metadata) -> bool {
    m.file_type().is_symlink() && !locations::placeholder(m)
}

fn environment_tree(root: &Path, relative: &str, draft: bool) -> Res<Tree> {
    let dir = root.join(relative);
    let m = fs::symlink_metadata(&dir).map_err(err)?;
    if linked(&m) || !m.is_dir() || !preview::disposable(&dir) {
        return Err("Not a Python environment or package cache".into());
    }
    // A package may ship SQL migrations, key fixtures or settings examples.
    // Only recognized tool-owned outputs have whole-cache semantics.
    let whole_cache = preview::dependency_folder(&dir)
        || preview::unity_package_cache(&dir)
        || preview::next_build(&dir)
        || (preview::tool_cache(&dir) && !preview::environment_marker(&dir));
    let mut members = Members::new();
    let mut bytes = 0u64;
    // Keep the parent handle live until every child has been inspected.
    let mut stack: Vec<(fs::ReadDir, Option<File>)> =
        vec![(fs::read_dir(&dir).map_err(err)?, None)];
    while let Some((entries, _)) = stack.last_mut() {
        let Some(entry) = entries.next() else {
            stack.pop();
            continue;
        };
        let entry = entry.map_err(err)?;
        let path = entry.path();
        // Windows already returned non-following metadata in the listing.
        // Only the initial review can use it. Confirmation re-stats each
        // name, then checks the actual handles before and during removal.
        // NTFS directory lengths in a listing can differ from handle metadata.
        let m = if draft && entry.file_type().map_err(err)?.is_file() {
            entry.metadata()
        } else {
            fs::symlink_metadata(&path)
        }
        .map_err(err)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid filename")?;
        // Installed packages ship certificates (certifi's cacert.pem), SQL
        // and key fixtures. Personal names count outside them.
        let packaged = || {
            path.strip_prefix(&dir).is_ok_and(|rel| {
                rel.parent().is_some_and(|p| {
                    p.components().any(|c| {
                        let c = c.as_os_str();
                        c.eq_ignore_ascii_case("site-packages")
                            || c.eq_ignore_ascii_case("dist-packages")
                            || c.eq_ignore_ascii_case("node_modules")
                            || c.eq_ignore_ascii_case("_deps")
                    })
                })
            })
        };
        if !whole_cache && private_member(name) && !packaged() {
            return Err(
                "Private settings, credentials or a database are inside this folder".into(),
            );
        }
        // A protected location is a folder; a file is beneath one only if
        // one of its folders is, and those are each checked here.
        if m.is_dir() && locations::protected_for_cleanup(&path) {
            return Err("Protected location inside the folder".into());
        }
        if path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(".projectarium-keep"))
        {
            return Err("A .projectarium-keep marker protects this folder".into());
        }
        // A checkout a build tool fetched (it names a remote) goes with the
        // folder; one without a remote stays protected (PA-I72).
        let fetched = || path.parent().is_some_and(preview::refetchable);
        if (name.eq_ignore_ascii_case(".git") && !fetched())
            || (name.eq_ignore_ascii_case("HEAD")
                && !path.parent().is_some_and(preview::fetched_git)
                && discovery::repository_marker(path.parent().ok_or("Missing member parent")?)?)
        {
            return Err("Nested repository inside the folder".into());
        }
        members.insert(path.as_os_str().to_owned(), Member::read(&m)?);
        if plain_link(&m) {
            continue;
        }
        if linked(&m) {
            return Err("Cloud placeholder or unsupported link inside the folder".into());
        }
        if m.is_dir() {
            #[cfg(windows)]
            let guard = Some(quarantine::checked_member(&path, true)?.0);
            #[cfg(not(windows))]
            let guard = None;
            stack.push((fs::read_dir(&path).map_err(err)?, guard));
        } else {
            bytes = bytes.checked_add(m.len()).ok_or("Size overflow")?;
        }
    }
    Ok(Tree {
        npm_lock: None,
        scratch: None,
        id: identity(&dir)?,
        bytes,
        entries: BTreeMap::new(),
        environment: Some(std::sync::Arc::new(members)),
    })
}

/// A Python virtual or conda environment anywhere in the project, recognized
/// by its marker rather than its name. Reviewed by metadata only.
pub(super) fn inspect_environment(root: &Path, relative: &str, draft: bool) -> Res<Tree> {
    if !codec::safe_name(relative) {
        return Err("Unsupported environment path".into());
    }
    let shared = SharedPaths::configured();
    let dir = root.join(relative);
    if shared.contains(&dir) || locations::protected_for_cleanup(&dir) {
        return Err("Shared or protected environment location".into());
    }
    #[cfg(windows)]
    let _hold = quarantine::archive_directory(&dir)?;
    actions::check_keep(&dir)?;
    environment_tree(root, relative, draft)
}

pub(super) fn inspect(root: &Path, relative: &str) -> Res<Tree> {
    #[cfg(windows)]
    {
        validate_name(relative)?;
        let _hold = quarantine::archive_directory(&root.join(relative))?;
        windows::snapshot(root, relative)
    }
    #[cfg(not(windows))]
    {
        let _ = (root, relative);
        Err("Folder quarantine requires Windows NTFS".into())
    }
}

pub(super) fn inspect_scratch(root: &Path, relative: &str, allowed: &[String]) -> Res<Tree> {
    #[cfg(windows)]
    {
        let prefix = format!("{relative}/");
        let members: Vec<_> = allowed
            .iter()
            .filter_map(|path| path.strip_prefix(&prefix).map(str::to_owned))
            .collect();
        if members.is_empty() || !codec::safe_name(relative) {
            return Err("No verified scratch output in this folder".into());
        }
        let _hold = quarantine::archive_directory(&root.join(relative))?;
        windows::snapshot_with(root, relative, Some(members), &|| Ok(())).map_err(|e| {
            if e == windows::UNKNOWN {
                "This ignored folder contains protected or unverified items. Eligible files can be recycled separately.".into()
            } else {
                e
            }
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (root, relative, allowed);
        Err("Folder quarantine requires Windows NTFS".into())
    }
}

#[cfg(windows)]
fn validate_name(relative: &str) -> Res<()> {
    match relative {
        "node_modules" | ".venv" | "venv" | "target" => Ok(()),
        _ => Err("Unsupported dependency folder".into()),
    }
}

pub(super) fn final_check(
    root: &Path,
    relative: &str,
    expected: &Tree,
    check_policy: &dyn Fn() -> Res<()>,
) -> Res<()> {
    if expected.environment.is_some() {
        if environment_tree(root, relative, false)? != *expected {
            return Err("Environment changed after review".into());
        }
        return check_policy();
    }
    #[cfg(windows)]
    {
        // move_checkout pins the top directory with DELETE access.
        // Do not attempt another exclusive open of that directory.
        if expected.scratch.is_none() {
            validate_name(relative)?;
        }
        if windows::snapshot_with(root, relative, expected.scratch.clone(), check_policy)?
            != *expected
        {
            return Err("Folder changed after review".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (root, relative, expected, check_policy);
        Err("Folder quarantine requires Windows NTFS".into())
    }
}

#[derive(Default)]
pub(super) struct Removed {
    pub logical: u64,
    pub allocated: u64,
    pub members: usize,
}

pub(super) fn delete_output(
    root: &Path,
    relative: &str,
    expected: &Tree,
    check: &dyn Fn() -> Res<()>,
    removed: &mut Removed,
) -> Res<()> {
    #[cfg(windows)]
    {
        if expected.environment.is_some() {
            return windows::delete_environment(root, relative, expected, check, removed);
        }
        windows::delete_output(root, relative, expected, check, removed)
    }
    #[cfg(not(windows))]
    {
        let _ = (root, relative, expected, check, removed);
        Err("Requires Windows NTFS".into())
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use serde_json::Value;
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeSet, io::Read, os::windows::fs::MetadataExt};
    use windows_sys::Win32::Storage::FileSystem::*;

    pub(super) const UNKNOWN: &str =
        "The folder contains unverified files or an unsupported layout";
    const MAX_MEMBERS: usize = 32_768;
    const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;

    struct Layout {
        kind: String,
        links: BTreeMap<String, (u32, u32)>,
        tree: Tree,
        handles: BTreeMap<String, File>,
        pending: BTreeSet<String>,
        shared: SharedPaths,
        /// A Deep clean folder: any ordinary names, every file hashed.
        generic: bool,
    }

    fn safe(path: &Path, shared: &SharedPaths) -> Res<fs::Metadata> {
        let m = fs::symlink_metadata(path).map_err(err)?;
        if linked(&m)
            || locations::placeholder(&m)
            || locations::protected_for_cleanup(path)
            || shared.contains(path)
            || m.file_attributes()
                & (FILE_ATTRIBUTE_HIDDEN
                    | FILE_ATTRIBUTE_SYSTEM
                    | FILE_ATTRIBUTE_READONLY
                    | FILE_ATTRIBUTE_COMPRESSED
                    | FILE_ATTRIBUTE_SPARSE_FILE
                    | FILE_ATTRIBUTE_ENCRYPTED)
                != 0
        {
            return Err("Protected dependency member".into());
        }
        Ok(m)
    }

    impl Layout {
        // Keep every descendant pinned throughout verification. Unknown entries
        // receive metadata checks only. Only positively identified files are read.
        fn collect(&mut self, dir: &Path, prefix: &str) -> Res<()> {
            let mut names = BTreeSet::new();
            for item in fs::read_dir(dir).map_err(err)? {
                let entry = item.map_err(err)?;
                let name = entry.file_name().into_string().map_err(|_| UNKNOWN)?;
                let rel = format!("{prefix}{name}");
                if self.handles.len() >= MAX_MEMBERS
                    || rel.split('/').count() > 24
                    || !codec::safe_name(&rel)
                    || !name.is_ascii()
                    || !names.insert(name.to_ascii_lowercase())
                    || name.contains('~')
                    || (self.generic && crate::policy::private(&name))
                    || (!self.generic
                        && name.starts_with('.')
                        && !matches!(
                            name.as_str(),
                            ".package-lock.json"
                                | ".bin"
                                | ".cargo-lock"
                                | ".cargo-artifact-lock"
                                | ".cargo-build-lock"
                                | ".fingerprint"
                                | ".rustc_info.json"
                                | ".gitignore"
                        ))
                    || matches!(
                        name.to_ascii_lowercase().as_str(),
                        "vendor" | "secrets.json" | "credentials" | "registry" | "cargo_home"
                    )
                    || !self.pending.insert(rel.clone())
                {
                    return Err(UNKNOWN.into());
                }
                let path = entry.path();
                let m = safe(&path, &self.shared)?;
                let (h, links) = quarantine::checked_member(&path, m.is_dir())?;
                let meta = h.metadata().map_err(err)?;
                let id = identity(&path)?;
                if meta.is_file() {
                    if links > 1 {
                        if self.kind != "target" || !id.starts_with("w-") {
                            return Err("A file has additional hard links".into());
                        }
                        let counts = self.links.entry(id.clone()).or_insert((links, 0));
                        if counts.0 != links {
                            return Err("Hard links changed".into());
                        }
                        counts.1 += 1;
                    }
                    self.tree.bytes = self
                        .tree
                        .bytes
                        .checked_add(meta.len())
                        .filter(|n| *n <= MAX_BYTES)
                        .ok_or(UNKNOWN)?;
                }
                self.tree
                    .entries
                    .insert(rel.clone(), (id, meta.modified().map_err(err)?, None));
                self.handles.insert(rel.clone(), h);
                if meta.is_dir() {
                    self.collect(&path, &format!("{rel}/"))?;
                }
            }
            Ok(())
        }

        // Open descendant handles prevent renames, but a new sibling may
        // have appeared during digest verification. Re-enumerate last.
        fn check_listing(&self, dir: &Path, prefix: &str) -> Res<usize> {
            let mut count = 0;
            for entry in fs::read_dir(dir).map_err(err)? {
                let entry = entry.map_err(err)?;
                let rel = format!(
                    "{prefix}{}",
                    entry.file_name().into_string().map_err(|_| UNKNOWN)?
                );
                let (id, _, hash) = self.tree.entries.get(&rel).ok_or(UNKNOWN)?;
                if identity(&entry.path())? != *id {
                    return Err(UNKNOWN.into());
                }
                count += 1;
                if hash.is_none() {
                    count += self.check_listing(&entry.path(), &format!("{rel}/"))?;
                }
            }
            Ok(count)
        }

        fn claim_dir(&mut self, path: &str) -> Res<()> {
            if !self
                .handles
                .get(path)
                .ok_or(UNKNOWN)?
                .metadata()
                .map_err(err)?
                .is_dir()
            {
                return Err(UNKNOWN.into());
            }
            self.pending.remove(path);
            Ok(())
        }

        fn claim(&mut self, path: &str, limit: u64) -> Res<Vec<u8>> {
            if !self.pending.remove(path) {
                return Err(UNKNOWN.into());
            }
            let mut base = path;
            while let Some((dir, _)) = base.rsplit_once('/') {
                self.claim_dir(dir)?;
                base = dir;
            }
            let h = self.handles.get(path).ok_or(UNKNOWN)?;
            let meta = h.metadata().map_err(err)?;
            if !meta.is_file() || meta.len() > limit {
                return Err(UNKNOWN.into());
            }
            let mut data = Vec::new();
            h.take(limit + 1).read_to_end(&mut data).map_err(err)?;
            if data.len() as u64 != meta.len() {
                return Err(UNKNOWN.into());
            }
            self.tree.entries.get_mut(path).ok_or(UNKNOWN)?.2 = Some(Sha256::digest(&data).into());
            Ok(data)
        }

        /// Like `claim`, but streams the digest so large files are not held
        /// in memory.
        fn claim_hash(&mut self, path: &str, limit: u64) -> Res<()> {
            if !self.pending.remove(path) {
                return Err(UNKNOWN.into());
            }
            let mut base = path;
            while let Some((dir, _)) = base.rsplit_once('/') {
                self.claim_dir(dir)?;
                base = dir;
            }
            let mut h = self.handles.get(path).ok_or(UNKNOWN)?;
            let meta = h.metadata().map_err(err)?;
            if !meta.is_file() || meta.len() > limit {
                return Err(UNKNOWN.into());
            }
            let mut digest = Sha256::new();
            let read = std::io::copy(&mut (&mut h).take(limit + 1), &mut digest).map_err(err)?;
            if read != meta.len() {
                return Err(UNKNOWN.into());
            }
            self.tree.entries.get_mut(path).ok_or(UNKNOWN)?.2 = Some(digest.finalize().into());
            Ok(())
        }

        fn text(&mut self, path: &str) -> Res<String> {
            String::from_utf8(self.claim(path, 4 * 1024 * 1024)?).map_err(err)
        }
    }
    mod cargo;
    mod npm;
    mod python;
    fn release(value: &str) -> bool {
        let mut parts = value.split('.');
        (0..3).all(|_| parts.next().is_some_and(|s| s.parse::<u32>().is_ok()))
            && parts.next().is_none()
    }
    fn component(s: &str) -> bool {
        !s.is_empty()
            && !s.starts_with('.')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }

    // PEP 376 RECORD digests use the URL-safe alphabet without padding.
    fn base64(data: &[u8]) -> String {
        const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let bits =
                chunk.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - chunk.len()));
            for i in 0..=chunk.len() {
                out.push(TABLE[((bits >> (18 - 6 * i)) & 63) as usize] as char);
            }
        }
        out
    }

    pub(super) fn delete_output(
        root: &Path,
        relative: &str,
        expected: &Tree,
        check: &dyn Fn() -> Res<()>,
        removed: &mut Removed,
    ) -> Res<()> {
        // A Deep clean folder has every member hashed and claimed; any
        // other folder must be a recognised dependency layout.
        if expected.scratch.is_none() {
            validate_name(relative)?;
        }
        let dir = root.join(relative);
        let _parents = quarantine::archive_directory(dir.parent().ok_or("Missing output parent")?)?;
        let top = quarantine::deletion_handle(&dir, true, 0)?;
        if !expected.id.starts_with("w-") || identity(&dir)? != expected.id {
            return Err(UNKNOWN.into());
        }
        super::final_check(root, relative, expected, check)?;
        // Reviewed names are sorted with parents first. Hold the directories
        // and single-link files until disposition. Cargo can publish multiple
        // names for one object. Windows needs exclusive access per link.
        let mut counts = BTreeMap::new();
        for (id, _, hash) in expected.entries.values() {
            if hash.is_some() {
                *counts.entry(id).or_insert(0u32) += 1;
            }
        }
        let shared = SharedPaths::configured();
        let pin = |name: &str, links: u32| -> Res<(File, u64)> {
            let (id, modified, hash) = &expected.entries[name];
            let path = dir.join(name);
            safe(&path, &shared)?;
            let mut file = quarantine::deletion_handle(&path, hash.is_none(), links)?;
            let meta = file.metadata().map_err(err)?;
            if !id.starts_with("w-")
                || identity(&path)? != *id
                || meta.modified().map_err(err)? != *modified
            {
                return Err(UNKNOWN.into());
            }
            let bytes = if let Some(hash) = hash {
                let mut digest = Sha256::new();
                std::io::copy(&mut file, &mut digest).map_err(err)?;
                if <[u8; 32]>::from(digest.finalize()) != *hash {
                    return Err(UNKNOWN.into());
                }
                meta.len()
            } else {
                0
            };
            Ok((file, bytes))
        };
        let mut handles = Vec::new();
        let mut aliases = Vec::new();
        for (name, (id, _, _)) in &expected.entries {
            let links = counts.get(id).copied().unwrap_or(0);
            let handle = pin(name, links)?;
            if links > 1 {
                if relative != "target" {
                    return Err(UNKNOWN.into());
                }
                aliases.push((name, id));
            } else {
                handles.push(handle);
            }
        }
        // Every member stays pinned from here to disposal. The Git, rule and
        // location checks run once, after the listing check below and
        // immediately before the first removal (PA-I58).
        actions::check_keep(&dir)?;
        for name in std::iter::once("").chain(
            expected
                .entries
                .iter()
                .filter(|(_, (_, _, h))| h.is_none())
                .map(|(s, _)| s.as_str()),
        ) {
            for child in fs::read_dir(dir.join(name)).map_err(err)? {
                let child = child.map_err(err)?;
                let key = child
                    .path()
                    .strip_prefix(&dir)
                    .map_err(err)?
                    .to_str()
                    .ok_or(UNKNOWN)?
                    .replace('\\', "/");
                if !expected.entries.contains_key(&key) {
                    return Err(UNKNOWN.into());
                }
            }
        }
        check()?;
        let mut dispose = |(file, bytes)| -> Res<()> {
            removed.allocated += quarantine::dispose(file)?;
            removed.logical += bytes;
            removed.members += 1;
            Ok(())
        };
        for (name, id) in aliases {
            let count = counts.get_mut(id).ok_or(UNKNOWN)?;
            dispose(pin(name, *count)?)?;
            *count -= 1;
        }
        for handle in handles.into_iter().rev() {
            dispose(handle)?;
        }
        quarantine::dispose(top).map(|_| ())
    }

    /// A pinned member of a disposable folder, in deletion order.
    struct Pinned {
        handle: File,
        size: u64,
        file: bool,
    }

    /// Pin one member against the reviewed metadata on the handle that
    /// will delete it. Opened without read access, so its contents are
    /// never read or scanned (R6.35).
    fn pin_member(path: &Path, members: &Members) -> Res<(Pinned, bool)> {
        let expected = members
            .get(path.as_os_str())
            .ok_or("New member after review")?;
        let handle = if expected.link {
            quarantine::link_handle(path)?
        } else {
            quarantine::unit_handle(path, expected.directory)?
        };
        let m = handle.metadata().map_err(err)?;
        if locations::placeholder(&m) || Member::read(&m)? != *expected {
            return Err("Folder member changed after review".into());
        }
        let folder = expected.directory && !expected.link;
        Ok((
            Pinned {
                handle,
                size: expected.size,
                file: !expected.directory && !expected.link,
            },
            folder,
        ))
    }

    /// Pin a member and everything below it, children before their folder.
    fn pin_tree(path: &Path, members: &Members, pinned: &mut Vec<Pinned>) -> Res<usize> {
        let (member, folder) = pin_member(path, members)?;
        let mut count = 1;
        if folder {
            for entry in fs::read_dir(path).map_err(err)? {
                count += pin_tree(&entry.map_err(err)?.path(), members, pinned)?;
            }
        }
        pinned.push(member);
        Ok(count)
    }

    fn children(dir: &Path) -> Res<Vec<PathBuf>> {
        fs::read_dir(dir)
            .map_err(err)?
            .map(|e| e.map(|e| e.path()).map_err(err))
            .collect()
    }

    /// Every member of a disposable folder, pinned. The top few levels are
    /// pinned first (`spine`), then the subtrees below them in parallel, so
    /// pinning and deleting a large folder use several threads. Nothing is
    /// deleted until every member is pinned.
    struct UnitPins {
        spine: Vec<Pinned>,
        groups: Vec<Vec<Pinned>>,
        count: usize,
    }

    fn pin_unit(dir: &Path, members: &Members) -> Res<UnitPins> {
        let threads = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(1, 8);
        let mut spine = vec![];
        let mut level = children(dir)?;
        for _ in 0..3 {
            if level.len() >= threads * 8 {
                break;
            }
            let mut next = vec![];
            let mut opened = false;
            for path in level {
                let folder = members
                    .get(path.as_os_str())
                    .is_some_and(|m| m.directory && !m.link);
                if folder {
                    spine.push(pin_member(&path, members)?.0);
                    next.extend(children(&path)?);
                    opened = true;
                } else {
                    next.push(path);
                }
            }
            level = next;
            if !opened {
                break;
            }
        }
        let mut parts: Vec<Vec<PathBuf>> = vec![vec![]; threads];
        for (n, path) in level.into_iter().enumerate() {
            parts[n % threads].push(path);
        }
        let results: Vec<Res<(Vec<Pinned>, usize)>> = std::thread::scope(|scope| {
            let jobs: Vec<_> = parts
                .into_iter()
                .map(|part| {
                    scope.spawn(move || {
                        let mut pinned = vec![];
                        let mut count = 0;
                        for path in part {
                            count += pin_tree(&path, members, &mut pinned)?;
                        }
                        Ok((pinned, count))
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|j| j.join().unwrap_or_else(|_| Err("Pinning stopped".into())))
                .collect()
        });
        let mut groups = vec![];
        let mut count = spine.len();
        for result in results {
            let (pinned, n) = result?;
            count += n;
            groups.push(pinned);
        }
        Ok(UnitPins {
            spine,
            groups,
            count,
        })
    }

    pub(super) fn delete_environment(
        root: &Path,
        relative: &str,
        expected: &Tree,
        check: &dyn Fn() -> Res<()>,
        removed: &mut Removed,
    ) -> Res<()> {
        let dir = root.join(relative);
        let _parents = quarantine::archive_directory(dir.parent().ok_or("Missing output parent")?)?;
        let top = quarantine::deletion_handle(&dir, true, 0)?;
        if identity(&dir)? != expected.id {
            return Err("Environment changed after review".into());
        }
        // Git, rule and location checks run once, after every member is
        // pinned and immediately before the first removal (PA-I58). Pinning
        // proves the folder holds exactly the reviewed members, so a new
        // keep marker or repository stops it.
        actions::check_keep(&dir)?;
        let members = expected
            .environment
            .as_deref()
            .ok_or("Missing reviewed members")?;
        let pins =
            pin_unit(&dir, members).map_err(|e| format!("Folder in use or protected: {e}"))?;
        if pins.count != members.len() {
            return Err("Folder changed before deletion".into());
        }
        check()?;
        let dispose = |pinned: Vec<Pinned>| -> (Removed, Res<()>) {
            let mut done = Removed::default();
            for p in pinned {
                match quarantine::dispose(p.handle) {
                    Ok(allocation) => {
                        if p.file {
                            done.allocated += allocation;
                            done.logical += p.size;
                        }
                        done.members += 1;
                    }
                    Err(e) => return (done, Err(e)),
                }
            }
            (done, Ok(()))
        };
        let outcomes: Vec<(Removed, Res<()>)> = std::thread::scope(|scope| {
            let jobs: Vec<_> = pins
                .groups
                .into_iter()
                .map(|group| scope.spawn(move || dispose(group)))
                .collect();
            jobs.into_iter()
                .map(|j| {
                    j.join()
                        .unwrap_or_else(|_| (Removed::default(), Err("Deletion stopped".into())))
                })
                .collect()
        });
        let mut failed = None;
        for (done, result) in outcomes {
            removed.allocated += done.allocated;
            removed.logical += done.logical;
            removed.members += done.members;
            if let Err(e) = result {
                failed.get_or_insert(e);
            }
        }
        if let Some(e) = failed {
            return Err(e);
        }
        let (done, result) = dispose(pins.spine.into_iter().rev().collect());
        removed.members += done.members;
        result?;
        quarantine::dispose(top).map(|_| ())
    }

    pub(super) fn snapshot(root: &Path, relative: &str) -> Res<Tree> {
        snapshot_with(root, relative, None, &|| Ok(()))
    }
    pub(super) fn snapshot_with(
        root: &Path,
        relative: &str,
        scratch: Option<Vec<String>>,
        check_policy: &dyn Fn() -> Res<()>,
    ) -> Res<Tree> {
        let dir = root.join(relative);
        let shared = SharedPaths::configured();
        if !safe(&dir, &shared)?.is_dir() {
            return Err(UNKNOWN.into());
        }
        actions::check_keep(&dir)?;
        let mut layout = Layout {
            kind: relative.into(),
            links: BTreeMap::new(),
            tree: Tree {
                npm_lock: None,
                scratch: None,
                id: identity(&dir)?,
                bytes: 0,
                entries: BTreeMap::new(),
                environment: None,
            },
            handles: BTreeMap::new(),
            pending: BTreeSet::new(),
            shared,
            generic: scratch.is_some(),
        };
        layout.collect(&dir, "")?;
        if layout.links.values().any(|(total, inside)| total != inside) {
            return Err("A build file is shared outside the target folder".into());
        }
        if let Some(files) = scratch {
            for file in &files {
                layout.claim_hash(file, 1024 * 1024 * 1024)?;
            }
            // Empty subfolders belong to the reviewed folder too.
            let rest = layout.pending.iter().cloned().collect::<Vec<_>>();
            for dir in rest {
                layout.claim_dir(&dir)?;
            }
            layout.tree.scratch = Some(files);
        } else if relative == "target" {
            layout.cargo()?;
        } else if relative == "node_modules" {
            layout.npm(root)?;
        } else {
            layout.venv()?;
        }
        // Large hashes can take time. Recheck external policy while the
        // member handles are still live, then verify the final listing.
        check_policy()?;
        actions::check_keep(&dir)?;
        if !layout.pending.is_empty()
            || layout.check_listing(&dir, "")? != layout.tree.entries.len()
        {
            return Err(UNKNOWN.into());
        }
        Ok(layout.tree)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    fn fixture() -> tempfile::TempDir {
        tempfile::tempdir_in(model::fixture_base()).unwrap()
    }
    fn npm(root: &Path) -> PathBuf {
        let dir = root.join("node_modules");
        fs::create_dir_all(dir.join("demo")).unwrap();
        fs::write(
            dir.join(".package-lock.json"),
            r#"{"lockfileVersion":3,"packages":{"node_modules/demo":{"version":"1.0.0"}}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("demo/package.json"),
            r#"{"name":"demo","version":"1.0.0","main":"index.js"}"#,
        )
        .unwrap();
        fs::write(dir.join("demo/index.js"), "export default 1").unwrap();
        dir
    }

    #[test]
    fn late_member_after_preflight_survives() {
        let tmp = fixture();
        let root = tmp.path().join("project");
        let dir = npm(&root);
        fs::write(root.join("package.json"), "{}").unwrap();
        let tree = inspect_environment(&root, "node_modules", true).unwrap();
        let late = dir.join("demo/work.txt");
        let calls = std::cell::Cell::new(0);
        let result = delete_output(
            &root,
            "node_modules",
            &tree,
            &|| {
                // The only Git and rule check runs after the preflight walk
                // (PA-I58). A member written then must still survive.
                calls.set(calls.get() + 1);
                fs::write(&late, "mine").map_err(err)?;
                Ok(())
            },
            &mut Removed::default(),
        );
        assert!(result.is_err());
        assert_eq!(calls.get(), 1);
        assert_eq!(fs::read_to_string(late).unwrap(), "mine");
    }

    #[test]
    fn verified_tree_move_revalidates_under_rename_handle() {
        let tmp = fixture();
        let root = tmp.path().join("project");
        let dir = npm(&root);
        let tree = inspect(&root, "node_modules").unwrap();
        let dest = tmp.path().join("quarantine/item");
        fs::create_dir(dest.parent().unwrap()).unwrap();
        let marker = root.join(".projectarium-keep");
        let late = quarantine::move_checkout(&dir, &dest, &tree.id, &|| {
            final_check(&root, "node_modules", &tree, &|| {
                fs::write(&marker, "").map_err(err)
            })
        });
        assert!(late.unwrap_err().contains(".projectarium-keep"));
        assert!(dir.exists() && !dest.exists());
        fs::remove_file(marker).unwrap();
        let move_tree = || {
            quarantine::move_checkout(&dir, &dest, &tree.id, &|| {
                final_check(&root, "node_modules", &tree, &|| Ok(()))
            })
        };
        let main = dir.join("demo/index.js");
        let time = fs::metadata(&main).unwrap().modified().unwrap();
        fs::write(&main, "export default 2").unwrap();
        File::options()
            .write(true)
            .open(&main)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert!(move_tree().is_err());
        assert!(main.exists());
        fs::write(&main, "export default 1").unwrap();
        File::options()
            .write(true)
            .open(&main)
            .unwrap()
            .set_modified(time)
            .unwrap();
        let unexpected = dir.join("notes.txt");
        fs::write(&unexpected, "local changes").unwrap();
        assert!(move_tree().is_err());
        fs::remove_file(&unexpected).unwrap();
        let fresh = inspect(&root, "node_modules").unwrap();
        quarantine::move_checkout(&dir, &dest, &fresh.id, &|| {
            final_check(&root, "node_modules", &fresh, &|| Ok(()))
        })
        .unwrap();
        assert_eq!(identity(&dest).unwrap(), fresh.id);
        assert_eq!(
            fs::read(dest.join("demo/index.js")).unwrap(),
            b"export default 1"
        );
    }

    #[test]
    fn npm_rejects_unknown_shared_protected_and_unowned_members() {
        let tmp = fixture();
        let root = tmp.path();
        let dir = npm(root);
        let check = || inspect(root, "node_modules");
        assert!(check().is_ok());
        assert!(inspect(root, "./node_modules").is_err());
        for file in [
            "demo/other.js",
            "demo/.projectarium-keep",
            "demo/.env",
            "demo/index.js:extra",
        ] {
            fs::write(dir.join(file), "test").unwrap();
            assert!(check().is_err());
            fs::remove_file(dir.join(file)).unwrap();
        }
        let copy = root.join("shared");
        fs::hard_link(dir.join("demo/index.js"), &copy).unwrap();
        assert!(check().is_err());
        fs::remove_file(copy).unwrap();
        assert!(check().is_ok());
        fs::write(
            dir.join("demo/package.json"),
            r#"{"name":"demo","version":"1.0.1"}"#,
        )
        .unwrap();
        assert!(check().is_err());
    }

    #[test]
    fn windows_venv_requires_consistent_digests_in_pip_record() {
        for name in [".venv", "venv"] {
            let tmp = fixture();
            let root = tmp.path();
            let dir = root.join(name);
            let site = dir.join("Lib/site-packages");
            fs::create_dir_all(&site).unwrap();
            fs::create_dir_all(dir.join("Scripts")).unwrap();
            let check = || inspect(root, name);
            fs::write(
                dir.join("pyvenv.cfg"),
                "home = C:\\Python312\ninclude-system-site-packages = false\nversion = 3.12.1\n",
            )
            .unwrap();
            assert!(check().is_err());
            fs::write(dir.join("Scripts/python.exe"), b"MZ fixture").unwrap();
            assert!(check().is_ok());
            let info = site.join("demo-1.0.0.dist-info");
            fs::create_dir(&info).unwrap();
            fs::write(info.join("METADATA"), "Name: demo\nVersion: 1.0.0\n").unwrap();
            fs::write(info.join("INSTALLER"), "pip\n").unwrap();
            fs::write(site.join("demo.py"), "pass\n").unwrap();
            assert!(check().is_err());
            fs::write(info.join("RECORD"),concat!(
                "demo-1.0.0.dist-info/METADATA,sha256=y0PbVwz4KZh5BYGE-u9ZX0kincMwrwWS_OSP9PazDpQ,26\n",
                "demo-1.0.0.dist-info/INSTALLER,sha256=zuuue4knoyJ-UwPPXg8fezS7VCrXJQrAP7zeNuwvFQg,4\n",
                "demo.py,sha256=n1bnYdeb_bNDBKASWGywTRa0Ne9hMAkal3AuVZJgovI,5\n",
                "demo-1.0.0.dist-info/RECORD,,\n"
            )).unwrap();
            check().unwrap();
            fs::write(site.join("demo.py"), "edit\n").unwrap();
            assert!(check().is_err());
        }
    }
}
