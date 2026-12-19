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
    /// A Python environment deleted as one unit: file count and newest
    /// modification (ms). Its members are not listed, pinned or hashed.
    environment: Option<(u64, u128)>,
}

/// Metadata summary of a Python environment. No file is opened or read.
/// A junction or symbolic link (never a cloud placeholder). Inside a
/// disposable folder it is removed as a link; its target is never entered.
pub(super) fn plain_link(m: &fs::Metadata) -> bool {
    m.file_type().is_symlink() && !locations::placeholder(m)
}

fn environment_tree(root: &Path, relative: &str) -> Res<Tree> {
    let dir = root.join(relative);
    let m = fs::symlink_metadata(&dir).map_err(err)?;
    if linked(&m) || !m.is_dir() || !preview::disposable(&dir) {
        return Err("Not a Python environment or package cache".into());
    }
    let (mut files, mut bytes, mut newest) = (0u64, 0u64, 0u128);
    let mut pending = vec![dir.clone()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).map_err(err)? {
            let path = entry.map_err(err)?.path();
            let m = fs::symlink_metadata(&path).map_err(err)?;
            if locations::sensitive(&path) || locations::inventory_only(&path) {
                return Err("Protected location inside the folder".into());
            }
            if path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(".projectarium-keep"))
            {
                return Err("A .projectarium-keep marker protects this folder".into());
            }
            if path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
            {
                return Err("Nested repository inside the folder".into());
            }
            let time = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            // Any added, removed, resized or retimed entry changes this
            // fingerprint, whatever its order in the listing.
            let mut entry_hash = <sha2::Sha256 as sha2::Digest>::new();
            sha2::Digest::update(&mut entry_hash, path.as_os_str().as_encoded_bytes());
            sha2::Digest::update(&mut entry_hash, m.len().to_le_bytes());
            sha2::Digest::update(&mut entry_hash, time.to_le_bytes());
            let digest = sha2::Digest::finalize(entry_hash);
            newest = newest.wrapping_add(u128::from_le_bytes(
                digest[..16].try_into().map_err(|_| "Digest")?,
            ));
            if plain_link(&m) {
                files += 1;
                continue;
            }
            if linked(&m) {
                return Err("Cloud placeholder or unsupported link inside the folder".into());
            }
            if m.is_dir() {
                pending.push(path);
            } else {
                files += 1;
                bytes = bytes.checked_add(m.len()).ok_or("Size overflow")?;
            }
        }
    }
    Ok(Tree {
        npm_lock: None,
        scratch: None,
        id: identity(&dir)?,
        bytes,
        entries: BTreeMap::new(),
        environment: Some((files, newest)),
    })
}

/// A Python virtual or conda environment anywhere in the project, recognized
/// by its marker rather than its name. Reviewed by metadata only.
pub(super) fn inspect_environment(root: &Path, relative: &str) -> Res<Tree> {
    if !codec::safe_name(relative) {
        return Err("Unsupported environment path".into());
    }
    let shared = SharedPaths::configured();
    let dir = root.join(relative);
    if shared.contains(&dir) || locations::sensitive(&dir) || locations::inventory_only(&dir) {
        return Err("Shared or protected environment location".into());
    }
    actions::check_keep(&dir)?;
    environment_tree(root, relative)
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
        windows::snapshot_with(root, relative, Some(members), &|| Ok(()))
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
        if environment_tree(root, relative)? != *expected {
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

    const UNKNOWN: &str = "The folder contains unverified files or an unsupported layout";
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
            || locations::sensitive(path)
            || locations::inventory_only(path)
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
        let _parents = quarantine::archive_directory(root)?;
        let dir = root.join(relative);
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
        check()?;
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

    /// Delete a reviewed Python environment, deepest entries first, by
    /// handle. Links fail closed; a file with other hard links loses only
    /// this name (conda links packages from its cache).
    pub(super) fn delete_environment(
        root: &Path,
        relative: &str,
        expected: &Tree,
        check: &dyn Fn() -> Res<()>,
        removed: &mut Removed,
    ) -> Res<()> {
        let _parents = quarantine::archive_directory(root)?;
        let dir = root.join(relative);
        let top = quarantine::deletion_handle(&dir, true, 0)?;
        if identity(&dir)? != expected.id || super::environment_tree(root, relative)? != *expected {
            return Err("Environment changed after review".into());
        }
        check()?;
        actions::check_keep(&dir)?;
        // Open every member for deletion first, so a running interpreter or
        // a locked file stops the cleanup before anything is removed.
        fn preflight(dir: &Path) -> Res<()> {
            for entry in fs::read_dir(dir).map_err(err)? {
                let path = entry.map_err(err)?.path();
                let m = fs::symlink_metadata(&path).map_err(err)?;
                if super::plain_link(&m) {
                    drop(quarantine::link_handle(&path)?);
                    continue;
                }
                if linked(&m) {
                    return Err("Unsupported link inside the folder".into());
                }
                if m.is_dir() {
                    preflight(&path)?;
                    drop(quarantine::deletion_handle(&path, true, 0)?);
                } else {
                    let (probe, links) = quarantine::checked_member(&path, false)?;
                    drop(probe);
                    drop(quarantine::deletion_handle(&path, false, links)?);
                }
            }
            Ok(())
        }
        preflight(&dir).map_err(|e| format!("Environment in use or protected: {e}"))?;
        check()?;
        fn remove(dir: &Path, removed: &mut Removed) -> Res<()> {
            for entry in fs::read_dir(dir).map_err(err)? {
                let path = entry.map_err(err)?.path();
                let m = fs::symlink_metadata(&path).map_err(err)?;
                if super::plain_link(&m) {
                    // The link itself goes; what it points to is untouched.
                    quarantine::dispose(quarantine::link_handle(&path)?)?;
                    removed.members += 1;
                    continue;
                }
                if linked(&m) {
                    return Err("Unsupported link inside the folder".into());
                }
                if m.is_dir() {
                    remove(&path, removed)?;
                    quarantine::dispose(quarantine::deletion_handle(&path, true, 0)?)?;
                } else {
                    let (probe, links) = quarantine::checked_member(&path, false)?;
                    drop(probe);
                    let file = quarantine::deletion_handle(&path, false, links)?;
                    removed.allocated += quarantine::dispose(file)?;
                    removed.logical += m.len();
                }
                removed.members += 1;
            }
            Ok(())
        }
        remove(&dir, removed)?;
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
