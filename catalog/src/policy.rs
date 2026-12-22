//! File allowlist for a freshly inspected, independent checkout. The caller
//! also verifies Git HEAD, the tracked set and the physical stamp at apply.
use model::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    path::Path,
};

fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

// Only open explicit markers and potential generated files. Refuse special
// files, shared identities and any symlink/reparse component before reading.
fn regular(root: &Path, relative: &str) -> Option<File> {
    let mut p = root.to_owned();
    let shared = SharedPaths::configured();
    for part in relative.split('/') {
        if matches!(part, "" | "." | "..") || part.contains(['\\', ':']) {
            return None;
        }
        p.push(part);
        if shared.contains(&p) || linked(&fs::symlink_metadata(&p).ok()?) {
            return None;
        }
    }
    if !fs::symlink_metadata(&p).ok()?.is_file() {
        return None;
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(p).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || linked(&meta) {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::*;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: live file handle and writable output storage.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
            || info.nNumberOfLinks != 1
        {
            return None;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return None;
        }
    }
    Some(file)
}

fn document(root: &Path, path: &str) -> Option<String> {
    const CAP: u64 = 256 * 1024;
    let mut body = String::new();
    regular(root, path)?
        .take(CAP + 1)
        .read_to_string(&mut body)
        .ok()?;
    (body.len() <= CAP as usize).then_some(body)
}

/// Tracked paths: files, links and submodule entries. `listing` is the index read by the live
/// inspection this check belongs to; without one, Git is asked again.
/// The state checks of an ordinary checkout, for a linked worktree or a
/// submodule whose `.git` file points at its Git folder (PA-I72). Per
/// checkout files live in `own`; refs, objects and config in `common`.
fn linked_git_state(root: &Path, dirs: &preview::GitDirs, report: &ProjectPreview) -> Res<()> {
    let file =
        |p: std::path::PathBuf| fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && !linked(&m));
    let dir =
        |p: std::path::PathBuf| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !linked(&m));
    let optional_file = |p: std::path::PathBuf| absent(&p) || file(p);
    let (own, common) = (&dirs.own, &dirs.common);
    let ok = report.head.is_some()
        && report.index_stamp.is_some()
        && dir(common.join("refs"))
        && dir(common.join("objects"))
        && file(own.join("HEAD"))
        && file(own.join("index"))
        && file(common.join("config"))
        && optional_file(common.join("info/exclude"))
        && optional_file(common.join("packed-refs"))
        && optional_file(root.join(".gitignore"))
        && (own != common || absent(&own.join("commondir")))
        && [
            "index.lock",
            "MERGE_HEAD",
            "rebase-merge",
            "rebase-apply",
            "info/sparse-checkout",
            "config.worktree",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "sequencer",
        ]
        .iter()
        .all(|name| {
            let path = own.join(name);
            absent(&path) || (*name == "index.lock" && crate::evidence::stale_lock(&path))
        })
        && [
            "objects/info/alternates",
            "objects/info/http-alternates",
            "info/sparse-checkout",
        ]
        .iter()
        .all(|name| absent(&common.join(name)));
    if ok {
        Ok(())
    } else {
        Err("Unsupported Git state or changed checkout".into())
    }
}

fn index(root: &Path, listing: Option<&[u8]>) -> Res<BTreeSet<String>> {
    let fresh;
    let listing = match listing {
        Some(l) => l,
        None => {
            let out = discovery::plumbing(root, &["ls-files", "--stage", "-z"], None)?;
            if !out.status.success() || !out.stderr.is_empty() {
                return Err("Cannot establish tracked context".into());
            }
            fresh = out.stdout;
            &fresh
        }
    };
    let raw = std::str::from_utf8(listing).map_err(|_| "Unsupported index encoding")?;
    let mut tracked = BTreeSet::new();
    for record in raw.split_terminator('\0') {
        let (header, path) = record.split_once('\t').ok_or("Invalid index record")?;
        // Tracked symbolic links (120000) and submodule entries (160000) are
        // tracked paths like any other and are never offered (PA-I72). A
        // conflict (a nonzero stage) still refuses.
        if !header.ends_with(" 0")
            || !(header.starts_with("100")
                || header.starts_with("120000 ")
                || header.starts_with("160000 "))
        {
            return Err("Non-regular or conflicted Git index entry".into());
        }
        tracked.insert(path.into());
    }
    Ok(tracked)
}

/// Names that suggest keys or credentials stay in place even in Deep clean.
pub(super) fn private(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    preview::database_member(&name)
        || name.starts_with(".env")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.ends_with(".pem")
        || name.ends_with(".key")
        || name.ends_with(".pfx")
        || name.ends_with(".p12")
        || matches!(
            name.as_str(),
            "keys" | "secrets" | "secrets.json" | "credentials" | ".ssh" | ".git"
        )
}

/// Accept interior ASCII spaces, but never relative or ambiguous components.
fn folder_name(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.starts_with(' ')
        && !s.ends_with(['.', ' '])
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b' '))
}

fn identifier(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn cargo(root: &Path, relative: &str, parts: &[&str]) -> bool {
    match parts {
        ["target", "debug" | "release", ".cargo-lock" | ".cargo-artifact-lock" | ".cargo-build-lock"] => {
            regular(root, relative)
                .and_then(|f| f.metadata().ok())
                .is_some_and(|m| m.len() == 0)
        }
        // Arbitrary libraries and archives may be unique. Only the local
        // compiler-probe cache with its expected bounded schema qualifies.
        ["target", ".rustc_info.json"] => document(root, relative)
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .is_some_and(|v| {
                v["rustc_fingerprint"].is_u64()
                    && v["outputs"].is_object()
                    && v["successes"].is_object()
                    && v.as_object().is_some_and(|m| m.len() == 3)
            }),
        _ => false,
    }
}

fn npm(root: &Path) -> Option<()> {
    let manifest: serde_json::Value =
        serde_json::from_str(&document(root, "package.json")?).ok()?;
    let name = manifest.get("name")?.as_str()?;
    let lock: serde_json::Value =
        serde_json::from_str(&document(root, "node_modules/.package-lock.json")?).ok()?;
    let keys = ["name", "version", "lockfileVersion", "requires", "packages"];
    (!name.is_empty()
        && lock["name"] == name
        && lock["lockfileVersion"] == 3
        && lock["requires"] == true
        && lock["packages"].as_object()?.iter().all(|(p, v)| {
            p.starts_with("node_modules/") && v.is_object() && v.get("link").is_none()
        })
        && lock.as_object()?.keys().all(|k| keys.contains(&k.as_str())))
    .then_some(())
}

fn python(root: &Path, relative: &str, parts: &[&str], config: &str) -> Option<()> {
    let [".venv" | "venv", "Lib", "site-packages", module @ .., "__pycache__", name] = parts else {
        return None;
    };
    if !module.iter().all(|part| identifier(part)) {
        return None;
    }
    let (stem, tag) = name.strip_suffix(".pyc")?.split_once(".cpython-")?;
    if !identifier(stem) {
        return None;
    }
    let magic: u16 = match tag {
        "310" => 3439,
        "311" => 3495,
        "312" => 3531,
        "313" => 3571,
        _ => return None,
    };
    let version = config.lines().find_map(|l| l.strip_prefix("version = "))?;
    if !config.lines().any(|l| {
        l.strip_prefix("home = ")
            .is_some_and(|v| !v.trim().is_empty())
    }) || !version.starts_with(&format!("3.{}.", &tag[1..]))
    {
        return None;
    }
    let mut header = [0; 17];
    regular(root, relative)?.read_exact(&mut header).ok()?;
    if header[..2] != magic.to_le_bytes()
        || header[2..4] != *b"\r\n"
        || header[4..8] != [0; 4]
        || header[16] != 0xe3
    {
        return None;
    }
    // A sourceless module may be the only copy. Require its source and
    // matching timestamp-based cache size without reading source contents.
    let base = relative.rsplit_once("/__pycache__/")?.0;
    let source = regular(root, &format!("{base}/{stem}.py"))?
        .metadata()
        .ok()?;
    if u64::from(u32::from_le_bytes(header[12..16].try_into().ok()?)) != source.len() {
        return None;
    }
    let time = source
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    (u64::from(u32::from_le_bytes(header[8..12].try_into().ok()?)) == time).then_some(())
}

// Deep clean (PA-8.1, owner decision 2026-12-19) offers every untracked file
// that the project's own .gitignore rules match, whatever its name. The Git
// adapter has already resolved precedence with and without global excludes;
// personal and global excludes never qualify. Confirm that the reported rule
// belongs to an actual, ordinary ancestor .gitignore. Private-looking names
// are excluded earlier by the inspection and below.
fn scratch(root: &Path, item: &PreviewItem, items: &BTreeMap<&str, &PreviewItem>) -> Option<()> {
    if item.group != "ignored" || item.decision != "review" || item.bytes.is_none() {
        return None;
    }
    let path = &item.path;
    let mut parts = path.split('/');
    let file = parts.next_back()?;
    if file.is_empty() || private(file) {
        return None;
    }
    let (source, rest) = item.rule.as_ref()?.split_once(':')?;
    let (line, pattern) = rest.split_once(": ")?;
    let line = line.parse::<usize>().ok()?.checked_sub(1)?;
    if pattern.is_empty() || pattern.starts_with('!') {
        return None;
    }
    if source != ".gitignore" {
        let prefix = source.strip_suffix("/.gitignore")?;
        if !path.strip_prefix(prefix)?.starts_with('/') {
            return None;
        }
    }
    let mut parent = String::new();
    for part in parts {
        if !folder_name(part)
            || private(part)
            || matches!(
                part.to_ascii_lowercase().as_str(),
                // Folders that may be shared stores. A `target`,
                // `node_modules` or `venv` without its tool's marker is an
                // ordinary ignored folder (PA-I72).
                "registry" | "shared" | "store" | "cargo_home"
            )
        {
            return None;
        }
        if !parent.is_empty() {
            parent.push('/')
        }
        parent.push_str(part);
        let dir = root.join(&parent);
        if items
            .get(parent.as_str())
            .is_some_and(|i| i.group != "ignored_folder")
            || !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !linked(&m))
            || !absent(&dir.join(".git"))
        {
            return None;
        }
        let ignore = format!("{parent}/.gitignore");
        if !absent(&root.join(&ignore)) && regular(root, &ignore).is_none() {
            return None;
        }
    }
    if document(root, source)?.lines().nth(line)? != pattern {
        return None;
    }
    let size = regular(root, path)?.metadata().ok()?.len();
    (item.bytes == Some(size)).then_some(())
}

// Git 2.56 omits the unborn-HEAD notice. Callers must independently establish
// the branch, require a successful fsck with empty stdout, and reject all
// other diagnostics, including warnings following either known notice.
pub(super) fn fsck_notices_match(stderr: &[u8], unborn_branch: Option<&str>) -> bool {
    let Some(branch) = unborn_branch else {
        return stderr.is_empty();
    };
    let no_refs = b"notice: No default references\n";
    stderr == no_refs
        || stderr
            == format!("notice: HEAD points to an unborn branch ({branch})\nnotice: No default references\n")
                .as_bytes()
}

#[test]
fn fsck_accepts_only_known_notices_for_a_verified_unborn_branch() {
    let legacy =
        b"notice: HEAD points to an unborn branch (topic/new)\nnotice: No default references\n";
    let current = b"notice: No default references\n";
    assert!(fsck_notices_match(legacy, Some("topic/new")));
    assert!(fsck_notices_match(current, Some("topic/new")));
    assert!(!fsck_notices_match(legacy, Some("different")));
    assert!(!fsck_notices_match(b"", Some("topic/new")));
    assert!(fsck_notices_match(b"", None));
    assert!(!fsck_notices_match(current, None));
    for accepted in [legacy.as_slice(), current.as_slice()] {
        let mut warning = accepted.to_vec();
        warning.extend_from_slice(b"warning: unexpected Git state\n");
        assert!(!fsck_notices_match(&warning, Some("topic/new")));
    }
}

// A symbolic initial branch can contain staged work. Every object must be
// a regular blob, and every staged blob must exist; a commit or tree means
// history the review cannot see. An empty rev-parse alone can also mean
// damaged Git metadata.
pub(super) fn initial(root: &Path) -> bool {
    unborn(root, false)
}

/// As `initial`, for cleanup: blobs left from staging twice are allowed.
/// Archive keeps them out, since they would not travel with it (PA-I72).
pub(super) fn unborn(root: &Path, stray_blobs: bool) -> bool {
    let verify = || -> Option<()> {
        for path in [
            "index.lock",
            "logs",
            "packed-refs",
            "ORIG_HEAD",
            "FETCH_HEAD",
            "shallow",
            "commondir",
            "worktrees",
            "modules",
            "config.worktree",
        ] {
            let full = root.join(".git").join(path);
            // A crashed Git leaves an index.lock behind, and a fetch that
            // found nothing leaves an empty FETCH_HEAD. Neither adds history.
            let leftover = (path == "index.lock" && crate::evidence::stale_lock(&full))
                || (path == "FETCH_HEAD"
                    && fs::symlink_metadata(&full)
                        .is_ok_and(|m| m.is_file() && !linked(&m) && m.len() == 0));
            if !leftover && !absent(&full) {
                return None;
            }
        }
        let mut blobs = BTreeSet::new();
        let mut loose = false;
        if !absent(&root.join(".git/index")) {
            regular(root, ".git/index")?;
            let staged = discovery::plumbing(root, &["ls-files", "--stage", "-z"], None).ok()?;
            if !staged.status.success() || !staged.stderr.is_empty() {
                return None;
            }
            let records = String::from_utf8(staged.stdout).ok()?;
            for record in records.split_terminator('\0') {
                let (header, _) = record.split_once('\t')?;
                let mut parts = header.split(' ');
                if !matches!(parts.next(), Some("100644" | "100755")) {
                    return None;
                }
                let id = parts.next()?;
                if parts.next() != Some("0")
                    || parts.next().is_some()
                    || !matches!(id.len(), 40 | 64)
                    || !id.bytes().all(|c| c.is_ascii_hexdigit())
                {
                    return None;
                }
                blobs.insert(id.to_owned());
            }
        }
        for (dir, allowed) in [("refs", ["heads", "tags"]), ("objects", ["info", "pack"])] {
            let base = root.join(".git").join(dir);
            let meta = fs::symlink_metadata(&base).ok()?;
            if !meta.is_dir() || linked(&meta) {
                return None;
            }
            for entry in fs::read_dir(base).ok()? {
                let entry = entry.ok()?;
                let meta = fs::symlink_metadata(entry.path()).ok()?;
                if !meta.is_dir() || linked(&meta) {
                    return None;
                }
                let name = entry.file_name().into_string().ok()?;
                if allowed.contains(&name.as_str()) {
                    if fs::read_dir(entry.path()).ok()?.next().is_some() {
                        return None;
                    }
                } else if dir == "objects"
                    && name.len() == 2
                    && name.bytes().all(|c| c.is_ascii_hexdigit())
                {
                    // Content staged and then staged again leaves older blobs
                    // behind. Any object is checked below to be a blob.
                    for object in fs::read_dir(entry.path()).ok()? {
                        let suffix = object.ok()?.file_name().into_string().ok()?;
                        regular(root, &format!(".git/objects/{name}/{suffix}"))?;
                        loose = true;
                    }
                } else {
                    return None;
                }
            }
        }
        // Without a commit there is no history to lose: every object must be
        // a blob (no commit or tree), and every staged blob must exist.
        if loose || !blobs.is_empty() {
            let out = discovery::plumbing(
                root,
                &[
                    "cat-file",
                    "--batch-all-objects",
                    "--batch-check=%(objecttype) %(objectname)",
                ],
                None,
            )
            .ok()?;
            if !out.status.success() || !out.stderr.is_empty() {
                return None;
            }
            for line in String::from_utf8(out.stdout).ok()?.lines() {
                if !blobs.remove(line.strip_prefix("blob ")?) && !stray_blobs {
                    return None;
                }
            }
            if !blobs.is_empty() {
                return None;
            }
        }
        let out = discovery::plumbing(root, &["symbolic-ref", "--quiet", "HEAD"], None).ok()?;
        let branch = String::from_utf8(out.stdout).ok()?;
        let name = branch.strip_prefix("refs/heads/")?.strip_suffix('\n')?;
        if !out.status.success()
            || !out.stderr.is_empty()
            || name.is_empty()
            || name.contains(['\r', '\n'])
            || document(root, ".git/HEAD")? != format!("ref: {branch}")
        {
            return None;
        }
        let out = discovery::plumbing(
            root,
            &["fsck", "--full", "--no-dangling", "--no-progress"],
            None,
        )
        .ok()?;
        (out.status.success()
            && out.stdout.is_empty()
            && fsck_notices_match(&out.stderr, Some(name)))
        .then_some(())
    };
    verify().is_some()
}

pub(super) fn tree_context(root: &Path, relative: &str) -> bool {
    match relative {
        "target" => {
            absent(&root.join(".cargo"))
                && std::env::var_os("CARGO_TARGET_DIR").is_none()
                && document(root, "Cargo.toml").is_some_and(|s| {
                    s.lines()
                        .any(|l| matches!(l.trim(), "[workspace]" | "[package]"))
                })
        }
        "node_modules" => {
            absent(&root.join(".npmrc"))
                && [
                    "NPM_CONFIG_CACHE",
                    "npm_config_cache",
                    "PNPM_HOME",
                    "YARN_CACHE_FOLDER",
                ]
                .iter()
                .all(|k| std::env::var_os(k).is_none())
                && document(root, "package.json")
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .is_some_and(|v| v.is_object() && v.get("workspaces").is_none())
        }
        "venv" | ".venv" => regular(root, &format!("{relative}/pyvenv.cfg")).is_some(),
        _ => false,
    }
}

pub(super) fn eligible(
    c: &Candidate,
    report: &ProjectPreview,
    mode: PreviewMode,
) -> Res<Vec<String>> {
    evaluate(c, report, mode, true, None)
}

/// For a new draft built directly from preview_chunks. Existing reviews
/// (including archive exclusions and confirmation) always use eligible.
/// `listing` is the index the same live inspection read, if any.
pub(super) fn eligible_from_inspection(
    c: &Candidate,
    report: &ProjectPreview,
    mode: PreviewMode,
    listing: Option<&[u8]>,
) -> Res<Vec<String>> {
    evaluate(c, report, mode, false, listing)
}

fn evaluate(
    c: &Candidate,
    report: &ProjectPreview,
    mode: PreviewMode,
    recheck: bool,
    listing: Option<&[u8]>,
) -> Res<Vec<String>> {
    let root = &c.path;
    // Linked worktrees elsewhere keep their own working trees; one
    // registered inside this checkout, or unreadable, still refuses.
    if let Some(blocker) = crate::evidence::worktree_blocker(root) {
        return Err(blocker);
    }
    if !preview::cleanable(c.kind)
        || c.id != report.id
        || report.path != *root
        || identity(root)? != c.id
    {
        return Err("Unsupported Git state or changed checkout".into());
    }
    let git = preview::git_dirs(root)?;
    match &git {
        // A folder without Git: nothing tracked, no ignore rules (PA-I72).
        None if c.kind == DiscoveryKind::Folder => {
            if crate::evidence::inside_git(root) {
                return Err("Folder lies inside another Git repository".into());
            }
        }
        None => return Err("Unsupported Git state or changed checkout".into()),
        Some(dirs) if dirs.pointer => linked_git_state(root, dirs, report)?,
        Some(_) => {
            if (report.head.is_none() && !unborn(root, true))
            || report.index_stamp.is_none()
            || [".git", ".git/refs", ".git/objects"]
                .iter()
                .any(|p| !fs::symlink_metadata(root.join(p)).is_ok_and(|m| m.is_dir() && !linked(&m)))
            || [".git/info", ".git/objects/info"].iter().any(|p| {
                !absent(&root.join(p))
                    && !fs::symlink_metadata(root.join(p)).is_ok_and(|m| m.is_dir() && !linked(&m))
            })
            || (report.head.is_some() && regular(root, ".git/index").is_none())
            || [".git/HEAD", ".git/config"]
                .iter()
                .any(|p| regular(root, p).is_none())
            || [".git/info/exclude", ".git/packed-refs", ".gitignore"]
                .iter()
                .any(|p| !absent(&root.join(p)) && regular(root, p).is_none())
            // A shallow clone and absorbed submodule folders (`.git/modules`)
            // concern only history and other working trees. Submodule working
            // trees are nested repositories and stay protected (PA-I72).
            || [
                "commondir",
                "index.lock",
                "MERGE_HEAD",
                "rebase-merge",
                "rebase-apply",
                "info/sparse-checkout",
                "objects/info/alternates",
                "objects/info/http-alternates",
                "config.worktree",
                "CHERRY_PICK_HEAD",
                "REVERT_HEAD",
                "sequencer",
            ]
            .iter()
            .any(|name| {
                let path = root.join(".git").join(name);
                let stale = *name == "index.lock" && crate::evidence::stale_lock(&path);
                !(absent(&path) || stale)
            }) {
                return Err("Unsupported Git state or changed checkout".into());
            }
        }
    }
    let tracked = if git.is_some() {
        index(root, listing)?
    } else {
        BTreeSet::new()
    };
    if recheck && mode == PreviewMode::Squeaky {
        let fresh = preview::inspect(c, mode)?;
        if serde_json::to_vec(&fresh).map_err(|e| e.to_string())?
            != serde_json::to_vec(&report.inspection).map_err(|e| e.to_string())?
        {
            return Err("Ignore or checkout evidence changed. Review again.".into());
        }
    }
    let items = report
        .inspection
        .items
        .iter()
        .map(|i| (i.path.as_str(), i))
        .collect::<BTreeMap<_, _>>();
    if items.len() != report.inspection.items.len() {
        return Err("Ambiguous path evidence".into());
    }
    let review = |p: &str| {
        items
            .get(p)
            .is_some_and(|i| i.group == "artifact" && i.decision == "review")
    };
    let cargo_context = review("target")
        && (tracked.contains("Cargo.toml")
            || (report.head.is_none()
                && items["target"]
                    .rule
                    .as_deref()
                    .is_some_and(|r| r.starts_with(".gitignore:"))))
        && tree_context(root, "target");
    let mut environments = BTreeMap::new();
    let mut result = Vec::new();
    for path in items.keys().copied() {
        if tracked.contains(path) {
            continue;
        }
        if !review(path) {
            if mode == PreviewMode::Squeaky && scratch(root, items[path], &items).is_some() {
                result.push(path.to_string());
            }
            continue;
        }
        let parts = path.split('/').collect::<Vec<_>>();
        if parts.len() < 2 || !review(parts[0]) {
            continue;
        }
        let recognized = match parts.as_slice() {
            ["target", ..] => cargo_context && cargo(root, path, &parts),
            ["node_modules", ".package-lock.json"] => {
                tracked.contains("package.json")
                    && absent(&root.join(".npmrc"))
                    && [
                        "NPM_CONFIG_CACHE",
                        "npm_config_cache",
                        "PNPM_HOME",
                        "YARN_CACHE_FOLDER",
                    ]
                    .iter()
                    .all(|key| std::env::var_os(key).is_none())
                    && npm(root).is_some()
            }
            [env @ (".venv" | "venv"), "Lib", "site-packages", .., "__pycache__", _] => {
                environments
                    .entry(*env)
                    .or_insert_with(|| document(root, &format!("{env}/pyvenv.cfg")))
                    .as_deref()
                    .is_some_and(|config| python(root, path, &parts, config).is_some())
            }
            _ => false,
        };
        if recognized {
            result.push(path.to_string());
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    struct Fixture {
        _temp: tempfile::TempDir,
        c: Candidate,
    }
    impl Fixture {
        fn new() -> Self {
            let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
            let path = tmp.path().join("Build café");
            fs::create_dir(&path).unwrap();
            let f = Self {
                c: Candidate {
                    id: identity(&path).unwrap(),
                    path,
                    ..Default::default()
                },
                _temp: tmp,
            };
            f.git(&["init", "-q"]);
            f.file("Cargo.toml", "[workspace]\n");
            f.file("package.json", r#"{"name":"fixture"}"#);
            f.file(".gitignore", "/target/\n/node_modules/\n/.venv/\n");
            f.git(&["add", "Cargo.toml", "package.json", ".gitignore"]);
            f.git(&["commit", "-qm", "fixture"]);
            f
        }
        fn file(&self, path: &str, data: impl AsRef<[u8]>) {
            let file = self.c.path.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, data).unwrap()
        }
        fn git(&self, args: &[&str]) {
            let mut git = Command::new("git");
            for (key, _) in std::env::vars_os() {
                if key
                    .to_string_lossy()
                    .to_ascii_uppercase()
                    .starts_with("GIT_")
                {
                    git.env_remove(key);
                }
            }
            let output = git
                .current_dir(&self.c.path)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", self._temp.path().join("empty"))
                .args([
                    "-c",
                    "core.hooksPath=/dev/null",
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success());
        }
        fn report(&self) -> ProjectPreview {
            ProjectPreview {
                id: self.c.id.clone(),
                path: self.c.path.clone(),
                head: Some("fixture".into()),
                index_stamp: Some("fixture".into()),
                inspection: preview::inspect(&self.c, PreviewMode::Artifacts).unwrap(),
            }
        }
        fn options(&self) -> Vec<String> {
            eligible(&self.c, &self.report(), PreviewMode::Artifacts).unwrap()
        }
        fn full_report(&self) -> ProjectPreview {
            ProjectPreview {
                inspection: preview::inspect(&self.c, PreviewMode::Squeaky).unwrap(),
                ..self.report()
            }
        }
        /// Folders offered whole (dependency and build units).
        fn units(&self, mode: PreviewMode) -> Vec<String> {
            preview::inspect(&self.c, mode)
                .unwrap()
                .items
                .into_iter()
                .filter(|i| i.group == "environment" && i.decision == "review")
                .map(|i| i.path)
                .collect()
        }
        fn squeaky(&self) -> Vec<String> {
            eligible(&self.c, &self.full_report(), PreviewMode::Squeaky).unwrap()
        }
    }
    #[test]
    fn ignored_files_under_interior_spaces_are_recyclable() {
        let f = Fixture::new();
        f.file(".gitignore", "*.tmp\n");
        for path in [
            "nested dir/scratch.tmp",
            "nested dir/.env.tmp",
            "nested dir/tracked.tmp",
        ] {
            f.file(path, "test");
        }
        f.git(&["add", "-f", "--", "nested dir/tracked.tmp"]);
        assert_eq!(f.squeaky(), ["nested dir/scratch.tmp"]);
        for part in [
            " leading",
            "trailing ",
            "nested dir.",
            "..",
            "a/b",
            "a\\b",
            "a:b",
        ] {
            assert!(!super::folder_name(part));
        }
    }
    #[test]
    fn local_rules_with_personal_collisions_and_negations() {
        let f = Fixture::new();
        let global = f._temp.path().join("personal");
        fs::write(&global, "*.tmp\ncompiler.log\n").unwrap();
        f.git(&["config", "core.excludesFile", global.to_str().unwrap()]);
        f.file(".git/info/exclude", "*.log\n");
        f.file(".gitignore", "/target/\n/scratch.tmp\nnested/*.tmp\n");
        f.file("nested/.gitignore", "!scratch.tmp\nbuild.log\n");
        for path in [
            "scratch.tmp",
            "generated.tmp",
            "build.log",
            "compiler.log",
            "nested/build.log",
            "nested/scratch.tmp",
            "nested/generated.tmp",
            "nested/notes.tmp",
            "target/debug/.cargo-lock",
        ] {
            f.file(path, "");
        }
        f.git(&["add", "-f", "--", "nested/generated.tmp"]);
        // target is offered as one folder (see units below), not file by file.
        assert!(f.options().is_empty());
        assert_eq!(f.units(PreviewMode::Artifacts), ["target"]);
        let report = f.full_report();
        assert_eq!(
            eligible(&f.c, &report, PreviewMode::Squeaky).unwrap(),
            // Deep clean (2026-12-19): any name the repository's own rules
            // match. Personal and info/exclude rules still never qualify.
            ["nested/build.log", "nested/notes.tmp", "scratch.tmp"]
        );
        f.file("nested/.gitignore", "!*.log\n");
        assert!(eligible(&f.c, &report, PreviewMode::Squeaky).is_err());
    }
    #[test]
    fn ignored_reference_sensitive_and_shared_data_stay_excluded() {
        let f = Fixture::new();
        f.file(".gitignore", "*.tmp\n*.log\nrefs/\n");
        for path in [
            "refs/clone/scratch.tmp",
            "private/build.log",
            ".ssh/build.log",
            "vendor/compiler.log",
            "shared/scratch.tmp",
            "personal.log",
            "linked/build.log",
            "temporary/scratch.tmp",
            "cache/generated.tmp",
        ] {
            f.file(path, "local");
        }
        f.git(&["init", "-q", "refs/clone"]);
        f.file("temporary/.gitignore", "*.tmp\n");
        fs::hard_link(
            f.c.path.join("temporary/.gitignore"),
            f._temp.path().join("external-rule"),
        )
        .unwrap();
        fs::hard_link(
            f.c.path.join("linked/build.log"),
            f._temp.path().join("external-data"),
        )
        .unwrap();
        // References, .ssh, vendor, shared storage, external rules and
        // hard-linked data stay excluded. Ordinary names now qualify.
        assert_eq!(
            f.squeaky(),
            ["cache/generated.tmp", "personal.log", "private/build.log"]
        );
    }
    #[test]
    fn cargo_and_node_folders_are_whole_units_only_beside_their_manifest() {
        let f = Fixture::new();
        f.file("target/debug/.cargo-lock", "");
        f.file(
            "target/handmade.txt",
            "anything inside goes with the folder",
        );
        f.file("node_modules/example/code.js", "x");
        f.file(
            "web/node_modules/orphan/code.js",
            "no package.json beside it",
        );
        for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
            assert_eq!(f.units(mode), ["node_modules", "target"], "{mode:?}");
        }
        fs::remove_file(f.c.path.join("Cargo.toml")).unwrap();
        assert_eq!(f.units(PreviewMode::Artifacts), ["node_modules"]);
    }
    #[test]
    fn shared_context_and_git_metadata_are_refused() {
        let f = Fixture::new();
        f.file("target/debug/.cargo-lock", "");
        let report = f.report();
        fs::hard_link(f.c.path.join("Cargo.toml"), f._temp.path().join("shared")).unwrap();
        assert!(eligible(&f.c, &report, PreviewMode::Artifacts)
            .unwrap()
            .is_empty());
        fs::hard_link(
            f.c.path.join(".git/config"),
            f._temp.path().join("external"),
        )
        .unwrap();
        assert!(eligible(&f.c, &report, PreviewMode::Artifacts).is_err());
    }
    #[test]
    fn tracked_descendant_and_unsupported_state_protect_files() {
        let f = Fixture::new();
        f.file("target/debug/.cargo-lock", "");
        f.file("target/private", "tracked");
        f.git(&["add", "-f", "--", "target/private"]);
        assert!(f.options().is_empty());
        let report = f.report();
        f.file(".git/index.lock", "");
        assert!(eligible(&f.c, &report, PreviewMode::Artifacts).is_err());
    }
    #[test]
    fn python_environment_is_one_item_and_its_caches_are_not_listed() {
        // Inside a Python environment nothing is inspected file by file: the
        // whole environment is reviewed as one folder (owner request,
        // 2026-12-19), so its caches are never separate options.
        let f = Fixture::new();
        let path = ".venv/Lib/site-packages/pkg/__pycache__/demo.cpython-312.pyc";
        f.file(".venv/pyvenv.cfg", "home = Python\nversion = 3.12.1\n");
        f.file(".venv/Lib/site-packages/pkg/demo.py", "test");
        f.file(path, "cache");
        let report = f.report();
        let items: Vec<_> = report
            .inspection
            .items
            .iter()
            .filter(|i| i.path.starts_with(".venv"))
            .collect();
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(
            (items[0].path.as_str(), items[0].group.as_str()),
            (".venv", "environment")
        );
        assert!(!f.options().iter().any(|p| p.ends_with(".pyc")));
    }
}
