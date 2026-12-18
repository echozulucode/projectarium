//! Live, local comparison of two independent, fully inspected Git trees.
//! Neither a matching origin nor cached tracking refs establish recoverability.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

fn git(dir: &Path, args: &[&str], input: Option<Vec<u8>>) -> Res<Vec<u8>> {
    let o = discovery::plumbing(dir, args, input)?;
    if !o.status.success() || !o.stderr.is_empty() {
        return Err(format!("Cannot verify local Git {} evidence", args[0]));
    }
    Ok(o.stdout)
}
fn text(dir: &Path, args: &[&str]) -> Res<String> {
    String::from_utf8(git(dir, args, None)?).map_err(|_| "Unsupported Git output encoding".into())
}
fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(PartialEq)]
enum Origin {
    Network(String),
    Local(String),
}

fn origin(dir: &Path, key: &[u8; 32]) -> Res<Origin> {
    let conf = text(
        dir,
        &[
            "config",
            "--local",
            "--no-includes",
            "--null",
            "--get-regexp",
            r"^remote\.",
        ],
    )?;
    let mut value = None;
    for pair in conf.split_terminator('\0') {
        match pair.split_once('\n') {
            Some(("remote.origin.url", url)) if value.is_none() => value = Some(url),
            Some(("remote.origin.fetch", _)) => (),
            _ => return Err("Multiple or unsupported remote configurations".into()),
        }
    }
    let raw = value.ok_or("Missing local origin configuration")?;
    let s = discovery::signals(dir, key);
    if s.stashes != Some(0) {
        return Err("Stash evidence is present or uncertain".into());
    }
    match (s.remote.as_str(), s.origin) {
        ("origin", Some(group)) => Ok(Origin::Network(group)),
        ("local", None) => {
            // The configured value is untrusted text. Never resolve, open or
            // query that location, even for a local development fixture.
            let p = Path::new(raw);
            let parent = dir.parent().ok_or("Missing checkout parent")?;
            if !p.is_absolute()
                || !matches!(p.parent(),Some(base) if base==parent||Some(base)==parent.parent())
                || p == dir
                || !p
                    .file_name()
                    .and_then(|f| f.to_str())
                    .is_some_and(codec::safe_name)
                || raw.chars().any(char::is_control)
                || raw.split(['/', '\\']).any(|c| c == "." || c == "..")
            {
                return Err("Unsupported local origin location".into());
            }
            Ok(Origin::Local(raw.to_owned()))
        }
        _ => Err("Missing or ambiguous origin".into()),
    }
}

fn verify_blobs(dir: &Path, files: &[(&str, &Member)]) -> Res<()> {
    if files.is_empty() {
        return Ok(());
    }
    let mut ids = Vec::new();
    for (id, _) in files {
        ids.extend_from_slice(id.as_bytes());
        ids.push(b'\n');
    }
    // Raw blobs only. No checkout, text conversion, clean filters or Git status.
    let output = git(dir, &["cat-file", "--batch"], Some(ids))?;
    let mut data = output.as_slice();
    for (id, file) in files {
        let header = format!("{id} blob {}\n", file.bytes);
        let content = data
            .strip_prefix(header.as_bytes())
            .ok_or("Tracked file size differs from HEAD")?;
        let n = usize::try_from(file.bytes).map_err(err)?;
        if content.get(n) != Some(&b'\n')
            || format!("{:x}", Sha256::digest(&content[..n])) != file.sha256
        {
            return Err("Tracked bytes differ from the committed blob".into());
        }
        data = &content[n + 1..];
    }
    if !data.is_empty() {
        return Err("Unexpected blob response".into());
    }
    Ok(())
}

fn clean(dir: &Path, members: &[Member]) -> Res<()> {
    let mut work = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    for m in members {
        if m.path == ".git" || m.path.starts_with(".git/") {
            continue;
        }
        if m.directory {
            dirs.insert(m.path.as_str());
        } else {
            work.insert(m.path.as_str(), m);
        }
    }
    let tree = text(dir, &["ls-tree", "-rz", "HEAD", "--"])?;
    let index = text(dir, &["ls-files", "--stage", "-z"])?;
    let mut staged = index.split_terminator('\0');
    let mut batch = Vec::new();
    let mut bytes = 0;
    const LIMIT: u64 = 32 * 1024 * 1024;
    for item in tree.split_terminator('\0') {
        let (header, name) = item.split_once('\t').ok_or("Unrecognized Git tree")?;
        let (mode, id) = header
            .split_once(" blob ")
            .ok_or("Unsupported Git object")?;
        if !matches!(mode, "100644" | "100755")
            || !oid(id)
            || staged.next() != Some(format!("{mode} {id} 0\t{name}").as_str())
        {
            return Err("Index differs from HEAD or contains unsupported entries".into());
        }
        let file = work.remove(name).ok_or("Missing tracked path")?;
        for (i, _) in name.match_indices('/') {
            dirs.remove(&name[..i]);
        }
        if file.bytes > LIMIT {
            return Err("Tracked file exceeds the 32 MiB verification limit".into());
        }
        if batch.len() >= 256 || bytes + file.bytes > LIMIT {
            verify_blobs(dir, &batch)?;
            batch.clear();
            bytes = 0;
        }
        bytes += file.bytes;
        batch.push((id, file));
    }
    if staged.next().is_some() || !work.is_empty() || !dirs.is_empty() {
        return Err("Staged, untracked or ignored paths remain".into());
    }
    verify_blobs(dir, &batch)
}

fn refs(dir: &Path) -> Res<BTreeMap<String, String>> {
    let mut refs = BTreeMap::new();
    for line in text(dir, &["for-each-ref", "--format=%(objectname) %(refname)"])?.lines() {
        let (id, name) = line.split_once(' ').ok_or("Invalid Git ref")?;
        if !oid(id)
            || !["refs/heads/", "refs/tags/", "refs/remotes/origin/"]
                .iter()
                .any(|s| name.starts_with(s))
            || refs.insert(name.to_owned(), id.to_owned()).is_some()
        {
            return Err("Unsupported or ambiguous refs".into());
        }
    }
    Ok(refs)
}
fn objects(dir: &Path, args: &[&str]) -> Res<BTreeSet<String>> {
    let mut set = BTreeSet::new();
    for id in text(dir, args)?.lines() {
        if !oid(id) || set.len() >= 500_000 {
            return Err("Invalid or oversized object inventory".into());
        }
        set.insert(id.to_owned());
    }
    if set.is_empty() {
        return Err("Empty object inventory".into());
    }
    Ok(set)
}

// Archive inspection already rejects links, external object stores, active
// hooks, config extensions and malformed history. Removal additionally refuses
// unfamiliar private data inside the Git directory, including empty directories.
fn private_metadata(
    files: &[Member],
    names: &BTreeMap<String, String>,
    objects: &BTreeSet<String>,
) -> Res<BTreeMap<String, String>> {
    let mut passive = BTreeMap::new();
    let mut parents = BTreeSet::new();
    for name in names.keys() {
        for (i, _) in name.match_indices('/') {
            parents.insert(&name[..i]);
        }
    }
    for file in files {
        let Some(path) = file.path.strip_prefix(".git/") else {
            continue;
        };
        let ref_path = path.strip_prefix("logs/").unwrap_or(path);
        if file.directory {
            if matches!(
                path,
                "branches"
                    | "hooks"
                    | "info"
                    | "objects"
                    | "objects/info"
                    | "objects/pack"
                    | "logs"
                    | "refs"
                    | "refs/heads"
                    | "refs/tags"
                    | "refs/remotes"
                    | "logs/refs"
                    | "logs/refs/heads"
                    | "logs/refs/remotes"
            ) || parents.contains(ref_path)
                || path
                    .strip_prefix("objects/")
                    .is_some_and(|p| p.len() == 2 && p.bytes().all(|c| c.is_ascii_hexdigit()))
            {
                continue;
            }
        } else {
            if matches!(
                path,
                "HEAD" | "config" | "index" | "packed-refs" | "logs/HEAD"
            ) || names.contains_key(ref_path)
            {
                continue;
            }
            if matches!(path, "COMMIT_EDITMSG" | "description" | "info/exclude")
                || path
                    .strip_prefix("hooks/")
                    .is_some_and(|s| !s.contains('/') && s.ends_with(".sample"))
            {
                passive.insert(path.to_owned(), file.sha256.clone());
                continue;
            }
            if let Some((pack, extension)) = path
                .strip_prefix("objects/pack/pack-")
                .and_then(|s| s.split_once('.'))
            {
                if oid(pack) && matches!(extension, "pack" | "idx" | "rev") {
                    continue;
                }
            }
            if let Some((prefix, suffix)) = path
                .strip_prefix("objects/")
                .and_then(|s| s.split_once('/'))
            {
                if prefix.len() == 2 && objects.contains(&format!("{prefix}{suffix}")) {
                    continue;
                }
            }
        }
        return Err("Unrecognized or transient private Git metadata".into());
    }
    Ok(passive)
}

struct CopyEvidence {
    passive: BTreeMap<String, String>,
    head: String,
    names: BTreeMap<String, String>,
    all: BTreeSet<String>,
}

fn inspect(dir: &Path, files: &[Member]) -> Res<CopyEvidence> {
    let branch = text(dir, &["symbolic-ref", "--quiet", "HEAD"])?;
    let names = refs(dir)?;
    let head = text(dir, &["rev-parse", "--verify", "--quiet", "HEAD"])?
        .trim_end()
        .to_owned();
    if !branch.starts_with("refs/heads/") || names.get(branch.trim_end()) != Some(&head) {
        return Err("An attached HEAD on a local branch is required".into());
    }
    if files.iter().any(|m| m.path == ".git/logs/refs/stash") {
        return Err("Stash history remains".into());
    }
    clean(dir, files)?;
    // Enumerate every local object, including packed, dangling and reflog-only
    // objects. All must still be reachable from the current named refs.
    let all = objects(
        dir,
        &[
            "cat-file",
            "--batch-all-objects",
            "--batch-check=%(objectname)",
        ],
    )?;
    let reachable = objects(
        dir,
        &["rev-list", "--objects", "--no-object-names", "--all", "--"],
    )?;
    if all != reachable {
        return Err("Unreachable or reflog-only Git objects remain".into());
    }
    let passive = private_metadata(files, &names, &all)?;
    Ok(CopyEvidence {
        head,
        names,
        all,
        passive,
    })
}

pub(super) fn prove(
    source: &Path,
    source_files: &[Member],
    keeper: &Path,
    keeper_files: &[Member],
    key: &[u8; 32],
) -> Res<String> {
    if source.starts_with(keeper)
        || keeper.starts_with(source)
        || identity(source)? == identity(keeper)?
        || identity(&source.join(".git"))? == identity(&keeper.join(".git"))?
    {
        return Err("Independent, non-overlapping checkouts required".into());
    }
    if origin(source, key)? != origin(keeper, key)? {
        return Err("Checkouts have different origins".into());
    }
    let candidate = inspect(source, source_files)?;
    let survivor = inspect(keeper, keeper_files)?;
    if candidate.head != survivor.head {
        if !survivor.all.contains(&candidate.head) {
            return Err(format!(
                "Removal blocked. The checkout to move has a commit ({}) missing from the keeper. Open the original to review that work.",
                &candidate.head[..12]
            ));
        }
        return Err("Removal blocked. The two checkouts point to different commits. Compare their history before choosing a copy.".into());
    }
    for (name, id) in &candidate.names {
        if !name.starts_with("refs/remotes/") && survivor.names.get(name) != Some(id) {
            if !survivor.all.contains(id) {
                return Err(format!(
                    "Removal blocked. A branch or tag in the checkout to move points to an object ({}) missing from the keeper.",
                    &id[..12]
                ));
            }
            return Err(
                "A local branch or tag is not preserved at its exact tip in the keeper.".into(),
            );
        }
    }
    // Even the source's tracking-only history must be reachable through
    // actual local branches/tags of the keeper. No remote is trusted.
    let preserved = objects(
        keeper,
        &[
            "rev-list",
            "--objects",
            "--no-object-names",
            "--branches",
            "--tags",
            "--",
        ],
    )?;
    if !candidate.all.is_subset(&preserved) || !preserved.is_subset(&survivor.all) {
        return Err("Keeper branches and tags do not preserve every local object".into());
    }
    if candidate.passive != survivor.passive {
        return Err("Private Git metadata differs between copies".into());
    }
    Ok(candidate.head)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::Command;

    fn setup(dir: &Path, args: &[&str]) {
        let mut command = Command::new("git");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                command.env_remove(k);
            }
        }
        let out = command
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "NUL")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_AUTHOR_DATE", "1700000000 +0000")
            .env("GIT_COMMITTER_DATE", "1700000000 +0000")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.autocrlf=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "fixture command failed: {}", args[0]);
    }

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let a = temp.path().join("samples/one");
        let b = temp.path().join("samples/two");
        for dir in [&a, &b] {
            fs::create_dir_all(dir.join("src")).unwrap();
            setup(dir, &["init", "-q", "-b", "main"]);
            fs::write(dir.join("src/body"), b"\x00\xffexample").unwrap();
            fs::write(dir.join(".gitignore"), "*.tmp\n").unwrap();
            setup(dir, &["add", "."]);
            setup(dir, &["commit", "-qm", "seed"]);
            setup(
                dir,
                &[
                    "config",
                    "remote.origin.url",
                    if dir == &a {
                        "https://example.invalid/team/project.git"
                    } else {
                        "git@example.invalid:team/project"
                    },
                ],
            );
            setup(dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
            setup(
                dir,
                &[
                    "symbolic-ref",
                    "refs/remotes/origin/HEAD",
                    "refs/remotes/origin/main",
                ],
            );
        }
        (temp, a, b)
    }
    fn check(a: &Path, b: &Path) -> Res<String> {
        let left = source::inspect(a, true, &|| Ok(())).unwrap().0;
        let right = source::inspect(b, true, &|| Ok(())).unwrap().0;
        prove(a, &left, b, &right, &[8; 32])
    }
    #[test]
    fn independently_preserved_clean_copy_and_local_origin_without_transport() {
        let (tmp, a, b) = fixture();
        let before = source::inspect(&a, true, &|| Ok(())).unwrap();
        let head = check(&a, &b).unwrap();
        assert!(oid(&head));
        assert_eq!(before, source::inspect(&a, true, &|| Ok(())).unwrap());
        // Deliberately absent. Config is only a grouping hint.
        let location = tmp.path().join("offline.git");
        for dir in [&a, &b] {
            setup(
                dir,
                &["config", "remote.origin.url", location.to_str().unwrap()],
            );
        }
        assert_eq!(check(&a, &b).unwrap(), head);
        assert!(!location.exists());
    }
    #[test]
    fn ignored_staged_and_same_size_drift_block() {
        let (_tmp, a, b) = fixture();
        let pristine = source::inspect(&a, true, &|| Ok(())).unwrap().0;
        fs::write(a.join("mine.tmp"), "work").unwrap();
        let extra = source::inspect(&a, true, &|| Ok(())).unwrap().0;
        assert!(clean(&a, &extra).is_err());
        fs::write(b.join("src/body"), b"\x00\xffchanged").unwrap();
        let drift = source::inspect(&b, true, &|| Ok(())).unwrap().0;
        assert!(clean(&b, &drift).is_err());
        setup(&a, &["add", "-f", "mine.tmp"]);
        assert!(clean(&a, &pristine).is_err());
    }
    #[test]
    fn distinguish_unique_work_from_a_different_checkout_position() {
        let (_tmp, a, b) = fixture();
        setup(&a, &["commit", "--allow-empty", "-qm", "only here"]);
        assert!(check(&a, &b)
            .unwrap_err()
            .contains("missing from the keeper"));
        assert!(check(&b, &a).unwrap_err().contains("different commits"));
        setup(&a, &["branch", "draft"]);
        setup(&a, &["update-ref", "refs/heads/main", "HEAD^"]);
        assert!(check(&a, &b)
            .unwrap_err()
            .contains("missing from the keeper"));
    }
    #[test]
    fn no_local_ref_loss_or_unreachable_history() {
        let (_tmp, a, b) = fixture();
        setup(&a, &["tag", "only-here"]);
        assert!(check(&a, &b).unwrap_err().contains("tag"));
        setup(&b, &["tag", "only-here"]);
        setup(&a, &["commit", "--allow-empty", "-qm", "abandoned"]);
        setup(&a, &["update-ref", "refs/heads/main", "HEAD^"]);
        let files = source::inspect(&a, true, &|| Ok(())).unwrap().0;
        assert!(inspect(&a, &files).err().unwrap().contains("reflog"));
    }
    #[test]
    fn tracking_only_tips_never_prove_preservation() {
        let (_tmp, a, b) = fixture();
        for dir in [&a, &b] {
            setup(dir, &["commit", "--allow-empty", "-qm", "unique"]);
            setup(dir, &["update-ref", "refs/remotes/origin/side", "HEAD"]);
            setup(dir, &["update-ref", "refs/heads/main", "HEAD^"]);
        }
        assert!(check(&a, &b).unwrap_err().contains("Keeper branches"));
    }
    #[test]
    fn stash_or_detached_head_blocks() {
        let (_tmp, a, b) = fixture();
        fs::write(a.join("src/body"), "unfinished work").unwrap();
        setup(&a, &["stash", "push", "-q"]);
        assert!(origin(&a, &[0; 32]).err().unwrap().contains("Stash"));
        setup(&b, &["checkout", "-q", "--detach", "HEAD"]);
        let files = source::inspect(&b, true, &|| Ok(())).unwrap().0;
        assert!(inspect(&b, &files).is_err());
    }

    #[test]
    fn extra_git_metadata_and_local_exclusions_are_protected() {
        let (_tmp, a, b) = fixture();
        fs::write(a.join(".git/private-notes"), "keep me").unwrap();
        let files = source::inspect(&a, true, &|| Ok(())).unwrap().0;
        assert!(inspect(&a, &files).err().unwrap().contains("metadata"));
        fs::remove_file(a.join(".git/private-notes")).unwrap();
        fs::write(a.join(".git/info/exclude"), "*.local\n").unwrap();
        assert!(check(&a, &b).unwrap_err().contains("metadata"));
    }
}
