//! Deterministic snapshot of an entire local checkout. A fresh snapshot of
//! the extracted tree must agree, including its independent Git observations.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    io::Read,
};

const MAX_ENTRIES: usize = 100_000;

pub(super) fn open_file(root: &Path, relative: &str) -> Res<File> {
    if !codec::safe_name(relative) {
        return Err("Unsafe member name".into());
    }
    #[cfg(windows)]
    {
        quarantine::read_file(root, relative)
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        Err("Archive access requires Windows NTFS".into())
    }
}

fn lock(path: &Path) -> Res<impl Sized> {
    #[cfg(windows)]
    {
        quarantine::archive_directory(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err::<(), _>("Archive access requires Windows NTFS".into())
    }
}

fn check_git_path(path: &str, directory: bool) -> Res<()> {
    let name = path.to_ascii_lowercase();
    if name.ends_with("/.gitmodules")
        || name == ".gitmodules"
        || name.ends_with("/.lfsconfig")
        || name == ".lfsconfig"
    {
        return Err("Submodule or LFS context unsupported".into());
    }
    if let Some(meta) = name.strip_prefix(".git/") {
        if matches!(
            meta,
            "objects/info/alternates"
                | "objects/info/http-alternates"
                | "commondir"
                | "gitdir"
                | "worktrees"
                | "modules"
                | "shallow"
                | "lfs"
                | "config.worktree"
                | "refs/replace"
                | "info/grafts"
                | "info/sparse-checkout"
                | "merge_head"
                | "rebase-apply"
                | "rebase-merge"
                | "cherry_pick_head"
                | "revert_head"
                | "sequencer"
        ) || meta.ends_with(".promisor")
            || meta.ends_with(".lock")
            || meta.starts_with("sharedindex.")
            || (meta.starts_with("hooks/") && (directory || !meta.ends_with(".sample")))
        {
            return Err("Shared, locked, dependent or unsupported Git metadata".into());
        }
    }
    Ok(())
}

fn digest(root: &Path, path: &str, git: bool, tick: &dyn Fn() -> Res<()>) -> Res<(u64, String)> {
    let mut f = open_file(root, path)?;
    let metadata = f.metadata().map_err(err)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut size = 0u64;
    let mut prefix = Vec::new();
    let attributes = git
        && (path
            .rsplit('/')
            .next()
            .is_some_and(|n| n.eq_ignore_ascii_case(".gitattributes"))
            || path.eq_ignore_ascii_case(".git/info/attributes"));
    if attributes && metadata.len() > 1024 * 1024 {
        return Err("Oversized Git attributes file".into());
    }
    loop {
        tick()?;
        let n = f.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        size = size.checked_add(n as u64).ok_or("File too large")?;
        if size > metadata.len() {
            return Err("Source file grew".into());
        }
        if attributes || (git && prefix.len() < 128 && !path.starts_with(".git/")) {
            let count = if attributes {
                n
            } else {
                n.min(128 - prefix.len())
            };
            prefix.extend_from_slice(&buf[..count]);
        }
        hasher.update(&buf[..n]);
    }
    if prefix.starts_with(b"version https://git-lfs.github.com/spec/")
        || prefix.starts_with(b"version https://hawser.github.com/spec/")
        || (attributes
            && String::from_utf8_lossy(&prefix)
                .to_ascii_lowercase()
                .contains("filter"))
    {
        return Err("LFS pointers or Git filter dependencies unsupported".into());
    }
    if metadata.len() != size
        || metadata.modified().map_err(err)?
            != f.metadata().map_err(err)?.modified().map_err(err)?
    {
        return Err("Source changed while reading".into());
    }
    Ok((size, format!("{:x}", hasher.finalize())))
}

struct Walk<'a> {
    root: &'a Path,
    git: bool,
    tick: &'a dyn Fn() -> Res<()>,
    shared: SharedPaths,
    verification: bool,
    names: HashSet<String>,
    members: Vec<Member>,
}
impl Walk<'_> {
    fn visit(&mut self, dir: &Path, prefix: &str) -> Res<()> {
        (self.tick)()?;
        let _hold = lock(dir)?;
        let mut entries = Vec::new();
        for entry in fs::read_dir(dir).map_err(err)? {
            (self.tick)()?;
            let entry = entry.map_err(err)?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Unsupported member name")?;
            let path = format!("{prefix}{name}");
            if self.names.len() >= MAX_ENTRIES
                || !codec::safe_name(&path)
                || !self.names.insert(path.to_uppercase())
            {
                return Err("Oversized, conflicting or unsafe member list".into());
            }
            // Verification copies live under app storage, which is outside all roots.
            if !self.verification
                && (locations::sensitive(&entry.path()) || locations::inventory_only(&entry.path()))
            {
                return Err("Protected location inside source".into());
            }
            let meta = fs::symlink_metadata(entry.path()).map_err(err)?;
            if linked(&meta)
                || !(meta.is_dir() || meta.is_file())
                || self.shared.contains(&entry.path())
            {
                return Err("Linked, special or shared archive member".into());
            }
            if name.eq_ignore_ascii_case(".git") && (!self.git || path != ".git" || !meta.is_dir())
            {
                return Err("Nested or external Git checkout".into());
            }
            if self.git {
                check_git_path(&path, meta.is_dir())?;
            }
            entries.push((path, meta.is_dir()));
        }
        if prefix != ".git/"
            && ["HEAD", "objects", "refs"]
                .iter()
                .all(|s| self.names.contains(&format!("{prefix}{s}").to_uppercase()))
        {
            return Err("Nested bare repository".into());
        }
        entries.sort_unstable();
        for (path, directory) in entries {
            let (bytes, sha256) = if directory {
                (0, String::new())
            } else {
                digest(self.root, &path, self.git, self.tick)?
            };
            self.members.push(Member {
                path: path.clone(),
                directory,
                bytes,
                sha256,
            });
            if directory {
                self.visit(&self.root.join(&path), &format!("{path}/"))?
            }
        }
        Ok(())
    }
}

fn config_supported(key: &str) -> bool {
    matches!(
        key,
        "core.repositoryformatversion"
            | "core.filemode"
            | "core.bare"
            | "core.logallrefupdates"
            | "core.symlinks"
            | "core.ignorecase"
            | "core.autocrlf"
            | "core.eol"
            | "core.longpaths"
            | "core.precomposeunicode"
            | "user.name"
            | "user.email"
            | "user.signingkey"
            | "commit.gpgsign"
            | "push.default"
            | "branch.autosetupmerge"
            | "init.defaultbranch"
    ) || (key.starts_with("remote.")
        && (key.ends_with(".url") || key.ends_with(".fetch") || key.ends_with(".pushurl")))
        || (key.starts_with("branch.")
            && (key.ends_with(".remote")
                || key.ends_with(".merge")
                || key.ends_with(".rebase")
                || key.ends_with(".vscode-merge-base")))
}

/// The object walk returns Git path hints, not a full tree per commit.
/// Inspect the contents of reported attribute blobs without checkout/filtering.
fn historical_attributes(root: &Path, objects: &str, tick: &dyn Fn() -> Res<()>) -> Res<()> {
    let mut ids = Vec::new();
    for record in objects.lines() {
        let Some((id, path)) = record.split_once(' ') else {
            continue;
        };
        let leaf = path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match leaf.as_str() {
            ".gitmodules" | ".lfsconfig" => {
                return Err("Historical submodule or LFS metadata".into())
            }
            ".gitattributes" => {
                if !matches!(id.len(), 40 | 64)
                    || !id.bytes().all(|c| c.is_ascii_hexdigit())
                    || ids.len() >= 4096
                {
                    return Err("Unsupported attributes history".into());
                }
                ids.push(id);
            }
            _ => (),
        }
    }
    for group in ids.chunks(32) {
        tick()?;
        let input = format!("{}\n", group.join("\n"));
        let out = discovery::plumbing(root, &["cat-file", "--batch"], Some(input.into_bytes()))?;
        if !out.status.success() || !out.stderr.is_empty() {
            return Err("Cannot verify attributes history".into());
        }
        let mut rest = out.stdout.as_slice();
        for id in group {
            let end = rest
                .iter()
                .position(|&b| b == b'\n')
                .ok_or("Missing blob header")?;
            let size = std::str::from_utf8(&rest[..end])
                .ok()
                .and_then(|header| header.strip_prefix(&format!("{id} blob ")))
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|s| *s <= 1024 * 1024)
                .ok_or("Invalid attribute blob")?;
            rest = &rest[end + 1..];
            if rest.get(size) != Some(&b'\n')
                || String::from_utf8_lossy(&rest[..size])
                    .to_ascii_lowercase()
                    .contains("filter")
            {
                return Err("Historical Git filters or invalid attributes".into());
            }
            rest = &rest[size + 1..];
        }
        if !rest.is_empty() {
            return Err("Unexpected Git attributes response".into());
        }
    }
    Ok(())
}

fn evidence(root: &Path, files: &[Member], tick: &dyn Fn() -> Res<()>) -> Res<String> {
    let entries: HashMap<_, _> = files.iter().map(|f| (f.path.as_str(), f)).collect();
    for name in [".git/config", ".git/HEAD"] {
        if entries.get(name).is_none_or(|m| m.directory) {
            return Err("Missing Git metadata".into());
        }
    }
    let _marker = lock(&root.join(".git"))?;
    let run = |args: &[&str]| -> Res<String> {
        tick()?;
        let out = discovery::plumbing(root, args, None)?;
        if !out.status.success() || !out.stderr.is_empty() {
            return Err(format!("Git {} verification failed", args[0]));
        }
        String::from_utf8(out.stdout).map_err(|_| "Unsupported Git evidence encoding".into())
    };
    let keys = run(&[
        "config",
        "--local",
        "--no-includes",
        "--name-only",
        "--list",
        "-z",
    ])?;
    if keys
        .split_terminator('\0')
        .any(|k| !config_supported(&k.to_ascii_lowercase()))
    {
        return Err("Git config contains unsupported settings or dependencies".into());
    }
    if run(&["rev-parse", "--is-inside-work-tree"])?.trim() != "true"
        || run(&["rev-parse", "--is-shallow-repository"])?.trim() != "false"
    {
        return Err("Not an ordinary complete Git checkout".into());
    }
    let refs = run(&["for-each-ref", "--format=%(objectname) %(refname)"])?;
    let unborn = refs.is_empty() && policy::initial(root);
    let (head, tree, expected_notices) = if unborn {
        let head = run(&["symbolic-ref", "--quiet", "HEAD"])?;
        let branch = head
            .strip_prefix("refs/heads/")
            .and_then(|s| s.strip_suffix('\n'))
            .ok_or("Invalid initial branch")?;
        if entries[".git/HEAD"].sha256 != format!("{:x}", Sha256::digest(format!("ref: {head}"))) {
            return Err("Initial Git branch changed".into());
        }
        let notices = format!(
            "notice: HEAD points to an unborn branch ({branch})\nnotice: No default references\n"
        );
        (head, String::new(), notices)
    } else {
        if entries.get(".git/index").is_none_or(|m| m.directory) {
            return Err("Invalid Git index".into());
        }
        let head = run(&["rev-parse", "--verify", "--quiet", "HEAD"])?;
        historical_attributes(
            root,
            &run(&["rev-list", "--objects", "--all", "HEAD", "--"])?,
            tick,
        )?;
        (head, run(&["ls-tree", "-rz", "HEAD", "--"])?, String::new())
    };
    let index = run(&["ls-files", "--stage", "-z"])?;
    if unborn && !index.is_empty() {
        let mut staged = String::new();
        for row in index.split_terminator('\0') {
            let (header, path) = row.split_once('\t').ok_or("Malformed index")?;
            let oid = header.split(' ').nth(1).ok_or("Missing staged object")?;
            if path.contains(['\n', '\r']) {
                return Err("Invalid staged name".into());
            }
            staged.push_str(&format!("{oid} {path}\n"));
        }
        historical_attributes(root, &staged, tick)?;
    }
    let flags = run(&["ls-files", "-v", "-z"])?;
    if flags.split_terminator('\0').any(|r| !r.starts_with("H ")) {
        return Err("Unmerged, sparse or hidden index entries".into());
    }
    let mut hash = Sha256::new();
    for listing in [&head, &refs, &tree, &index] {
        hash.update((listing.len() as u64).to_le_bytes());
        hash.update(listing.as_bytes());
    }
    // Index + HEAD and exact worktree digests capture staged, modified and
    // missing paths independently of extraction timestamps. No clean filters.
    for listing in [&tree, &index] {
        for record in listing.split_terminator('\0') {
            let (header, path) = record.split_once('\t').ok_or("Invalid Git record")?;
            if !(header.starts_with("100644 ") || header.starts_with("100755 "))
                || !codec::safe_name(path)
            {
                return Err("Unsupported Git link, mode or tracked path".into());
            }
            hash.update(
                entries
                    .get(path)
                    .map_or("missing", |m| m.sha256.as_str())
                    .as_bytes(),
            );
            hash.update([0]);
        }
    }
    let others = run(&["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in others.split_terminator('\0') {
        if !entries.contains_key(path) {
            return Err("Untracked path changed".into());
        }
    }
    hash.update(others.as_bytes());
    tick()?;
    let fsck = discovery::plumbing(
        root,
        &["fsck", "--full", "--no-dangling", "--no-progress"],
        None,
    )?;
    if !fsck.status.success()
        || !fsck.stdout.is_empty()
        || fsck.stderr != expected_notices.as_bytes()
    {
        return Err("Incomplete Git object graph".into());
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub(super) fn inspect(
    root: &Path,
    git: bool,
    tick: &dyn Fn() -> Res<()>,
) -> Res<(Vec<Member>, Option<String>)> {
    inspect_tree(root, git, tick, false)
}
pub(super) fn inspect_tree(
    root: &Path,
    git: bool,
    tick: &dyn Fn() -> Res<()>,
    verification: bool,
) -> Res<(Vec<Member>, Option<String>)> {
    let _root = lock(root)?;
    let members = inventory(root, git, tick, verification)?;
    let fingerprint = if git {
        Some(evidence(root, &members, tick)?)
    } else {
        None
    };
    tick()?;
    Ok((members, fingerprint))
}

pub(super) fn inventory(
    root: &Path,
    git: bool,
    tick: &dyn Fn() -> Res<()>,
    verification: bool,
) -> Res<Vec<Member>> {
    let mut state = Walk {
        root,
        git,
        tick,
        shared: SharedPaths::configured(),
        verification,
        names: HashSet::new(),
        members: Vec::new(),
    };
    state.visit(root, "")?;
    state.members.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(state.members)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    fn git(dir: &Path, args: &[&str]) {
        let mut cmd = std::process::Command::new("git");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                cmd.env_remove(k);
            }
        }
        let out = cmd
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", dir.join(".missing"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "user.name=Local",
                "-c",
                "user.email=local@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
    }
    fn checkout(dir: &Path) {
        fs::create_dir(dir).unwrap();
        git(dir, &["init", "-q"]);
        fs::write(dir.join(".gitignore"), "*.tmp\n").unwrap();
        fs::write(dir.join("source.rs"), "first").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "seed"]);
        fs::write(dir.join("source.rs"), "staged").unwrap();
        git(dir, &["add", "source.rs"]);
        fs::write(dir.join("source.rs"), "working").unwrap();
        fs::write(dir.join("untracked.txt"), "local").unwrap();
        fs::write(dir.join("ignored.tmp"), b"\x00\x01\x02").unwrap();
        fs::create_dir(dir.join("empty")).unwrap();
    }
    #[test]
    fn portable_evidence_retains_staged_unstaged_untracked_and_ignored() {
        let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = t.path().join("test & café");
        checkout(&root);
        let copy = t.path().join("copy");
        fs::create_dir(&copy).unwrap();
        let original = inspect(&root, true, &|| Ok(())).unwrap();
        assert!(original.1.is_some());
        for member in &original.0 {
            let output = copy.join(&member.path);
            if member.directory {
                fs::create_dir(output).unwrap();
            } else {
                fs::write(output, fs::read(root.join(&member.path)).unwrap()).unwrap();
            }
        }
        assert_eq!(inspect(&copy, true, &|| Ok(())).unwrap(), original);
        assert_eq!(fs::read(copy.join("ignored.tmp")).unwrap(), [0, 1, 2]);
        assert!(copy.join("empty").is_dir());
        fs::write(copy.join("source.rs"), "edited").unwrap();
        assert_ne!(inspect(&copy, true, &|| Ok(())).unwrap().1, original.1);
        assert_eq!(inspect(&root, true, &|| Ok(())).unwrap(), original);
    }
    #[test]
    fn dependencies_and_incomplete_history_fail_closed() {
        let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = t.path().join("project");
        checkout(&root);
        for rel in [
            ".git/objects/info/alternates",
            ".git/shallow",
            ".git/objects/pack/partial.promisor",
            ".gitmodules",
            ".git/index.lock",
        ] {
            let path = root.join(rel);
            fs::write(&path, "blocked").unwrap();
            assert!(inspect(&root, true, &|| Ok(())).is_err(), "{rel}");
            fs::remove_file(path).unwrap();
        }
        fs::write(root.join(".gitattributes"), "*.data filter=lfs\n").unwrap();
        assert!(inspect(&root, true, &|| Ok(())).is_err());
        fs::remove_file(root.join(".gitattributes")).unwrap();
        git(&root, &["config", "fsck.missingEmail", "ignore"]);
        assert!(inspect(&root, true, &|| Ok(())).is_err());
    }
    #[test]
    fn folders_reject_nested_git_and_links_and_honor_cancel() {
        let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let dir = t.path().join("folder");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("README.md"), "fixture").unwrap();
        assert_eq!(inspect(&dir, false, &|| Ok(())).unwrap().1, None);
        assert!(inspect(&dir, false, &|| Err("cancel".into())).is_err());
        fs::hard_link(dir.join("README.md"), t.path().join("outside")).unwrap();
        assert!(inspect(&dir, false, &|| Ok(())).is_err());
        fs::remove_file(t.path().join("outside")).unwrap();
        checkout(&dir.join("nested"));
        assert!(inspect(&dir, false, &|| Ok(())).is_err());
    }

    #[test]
    fn unborn_checkout_rejects_non_branch_head_and_unreachable_blob() {
        let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = t.path().join("new");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        let head = root.join(".git/HEAD");
        fs::write(&head, "ref: refs/tags/new\n").unwrap();
        assert!(inspect(&root, true, &|| Ok(())).is_err());
        fs::write(&head, "ref: refs/heads/main\n").unwrap();
        fs::write(root.join("new.txt"), "untracked").unwrap();
        git(&root, &["hash-object", "-w", "--", "new.txt"]);
        assert!(!root.join(".git/index").exists());
        assert!(inspect(&root, true, &|| Ok(())).is_err());
    }

    #[test]
    fn missing_object_graph_is_not_archivable() {
        let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = t.path().join("project");
        checkout(&root);
        let objects = root.join(".git/objects");
        let loose = fs::read_dir(&objects)
            .unwrap()
            .flatten()
            .find(|e| e.file_name().len() == 2)
            .unwrap();
        fs::rename(loose.path(), t.path().join("missing")).unwrap();
        assert!(inspect(&root, true, &|| Ok(())).is_err());
    }

    #[test]
    fn retained_attributes_history_protects_filter_dependencies() {
        let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = t.path().join("project");
        checkout(&root);
        let path = root.join(".gitattributes");
        fs::write(&path, "* text=auto\n").unwrap();
        git(&root, &["add", ".gitattributes"]);
        git(&root, &["commit", "-qm", "ordinary attributes"]);
        inspect(&root, true, &|| Ok(())).unwrap();
        fs::write(&path, "*.media filter=lfs\n").unwrap();
        git(&root, &["add", ".gitattributes"]);
        git(&root, &["commit", "-qm", "historical filter"]);
        fs::write(&path, "* text=auto\n").unwrap();
        git(&root, &["add", ".gitattributes"]);
        git(&root, &["commit", "-qm", "reverted filter"]);
        let error = inspect(&root, true, &|| Ok(())).unwrap_err();
        assert!(error.contains("Historical Git filters"), "{error}");
    }
}

/// Something an archive leaves out, and why.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Omission {
    pub path: String,
    pub reason: String,
    /// Not recreatable and not saved: the project folder must be kept if
    /// it is to be deleted after archiving.
    pub keep: bool,
}

/// Folder names that are always tool output or caches.
fn rebuildable_name(name: &str, dir: &Path) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    Some(match lower.as_str() {
        "node_modules" => "Installed packages",
        "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".tox" | ".nox"
        | ".eggs" => "Python cache",
        ".next" | ".nuxt" | ".svelte-kit" | ".turbo" | ".parcel-cache" | ".angular" | ".vite" => {
            "Build output"
        }
        ".cache" | ".gradle" | ".dart_tool" | ".vs" => "Tool cache",
        "target" if dir.parent().is_some_and(|p| p.join("Cargo.toml").is_file()) => {
            "Cargo build output"
        }
        _ if preview::disposable(dir) => "Build output, environment or cache",
        _ => return None,
    })
}

/// The files an archive holds, after leaving out what a project does not
/// need to be rebuilt (PA-I72): Git data, installed packages, environments,
/// caches and build output (`generated`, relative folders found by the
/// cleanup inspection), and anything that cannot be packed. Only a file
/// count beyond the archive limit is an error.
pub(super) fn archive_inventory(
    root: &Path,
    generated: &BTreeSet<String>,
    tracked: &BTreeSet<String>,
    tick: &dyn Fn() -> Res<()>,
) -> Res<(Vec<Member>, Vec<Omission>)> {
    let _root = lock(root)?;
    let shared = SharedPaths::configured();
    let mut names = HashSet::new();
    let mut members = Vec::new();
    let mut omitted = Vec::new();
    let holds_tracked = |p: &str| {
        let prefix = format!("{p}/");
        tracked.contains(p)
            || tracked
                .range(prefix.clone()..)
                .next()
                .is_some_and(|t| t.starts_with(&prefix))
    };
    let mut pending = vec![String::new()];
    while let Some(prefix) = pending.pop() {
        tick()?;
        let dir = if prefix.is_empty() {
            root.to_path_buf()
        } else {
            root.join(&prefix)
        };
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                omitted.push(Omission {
                    path: prefix.clone(),
                    reason: format!("Folder could not be read ({e})"),
                    keep: true,
                });
                continue;
            }
        };
        let mut found = Vec::new();
        for entry in entries {
            tick()?;
            let Ok(entry) = entry else { continue };
            let Ok(name) = entry.file_name().into_string() else {
                omitted.push(Omission {
                    path: format!("{prefix}{}", entry.file_name().to_string_lossy()),
                    reason: "Name not allowed in a ZIP".into(),
                    keep: true,
                });
                continue;
            };
            found.push(name);
        }
        found.sort_unstable();
        for name in found {
            let path = format!("{prefix}{name}");
            let full = root.join(&path);
            let mut omit = |reason: &str, keep: bool| {
                omitted.push(Omission {
                    path: path.clone(),
                    reason: reason.into(),
                    keep,
                })
            };
            let Ok(meta) = fs::symlink_metadata(&full) else {
                omit("Could not be read", true);
                continue;
            };
            if name.eq_ignore_ascii_case(".git") {
                // Nested repositories with nowhere to fetch from hold the
                // only copy of their history.
                let keep = !prefix.is_empty() && !preview::refetchable(&dir);
                omit("Git history", keep);
                continue;
            }
            if locations::placeholder(&meta) {
                omit("Online-only file; not on this computer", true);
                continue;
            }
            if linked(&meta) {
                omit("Link; what it points to is not archived", false);
                continue;
            }
            if !(meta.is_dir() || meta.is_file()) || shared.contains(&full) {
                omit("Special or shared item", true);
                continue;
            }
            if locations::sensitive(&full) || locations::inventory_only(&full) {
                omit("Protected location", true);
                continue;
            }
            if !codec::safe_name(&path) {
                omit("Name not allowed in a ZIP", true);
                continue;
            }
            if !names.insert(path.to_uppercase()) {
                omit("Same name as another item except for letter case", true);
                continue;
            }
            if meta.is_dir() && !holds_tracked(&path) {
                if generated.contains(&path) {
                    omit("Rebuildable: build output, environment or cache", false);
                    continue;
                }
                if let Some(reason) = rebuildable_name(&name, &full) {
                    omit(&format!("Rebuildable: {reason}"), false);
                    continue;
                }
            }
            if members.len() >= MAX_ENTRIES {
                return Err(format!(
                    "More than {MAX_ENTRIES} files would go into the ZIP, even after leaving out Git data, packages, caches and build output. Choose Deep clean, or zip the folder with File Explorer."
                ));
            }
            if meta.is_dir() {
                members.push(Member {
                    path: path.clone(),
                    directory: true,
                    bytes: 0,
                    sha256: String::new(),
                });
                pending.push(format!("{path}/"));
            } else {
                match digest(root, &path, false, tick) {
                    Ok((bytes, sha256)) => members.push(Member {
                        path,
                        directory: false,
                        bytes,
                        sha256,
                    }),
                    Err(e) if e.contains("anceled") => return Err(e),
                    Err(e) => omit(&format!("Could not be read ({e})"), true),
                }
            }
        }
    }
    members.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    omitted.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok((members, omitted))
}
