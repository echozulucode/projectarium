//! Local inventory only. A parent decides which directories may be probed.
use model::*;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        LazyLock, Mutex,
    },
};

const MAX_CHILD_DEPTH: usize = 6;
const MAX_CHILD_DIRS: usize = 1024;

// Only a display timestamp is memoized. Repository boundaries, pointers,
// ignore rules and HEAD resolution always come from the current scan.
type CommitKey = (String, String);
#[derive(Default)]
struct CommitTimes {
    times: HashMap<CommitKey, i64>,
    order: VecDeque<CommitKey>,
}
static COMMIT_TIMES: LazyLock<Mutex<CommitTimes>> = LazyLock::new(Mutex::default);
impl CommitTimes {
    fn insert(&mut self, key: CommitKey, value: i64) {
        if self.times.contains_key(&key) {
            return;
        }
        if self.order.len() >= 8192 {
            if let Some(old) = self.order.pop_front() {
                self.times.remove(&old);
            }
        }
        self.order.push_back(key.clone());
        self.times.insert(key, value);
    }
}

/// Called with projects as soon as they are found, from any worker.
pub type Found<'a> = dyn Fn(&[Candidate]) + Send + Sync + 'a;

/// Repositories are checked by this many workers; Git process start-up
/// dominates discovery time on Windows.
const WORKERS: usize = 8;

struct Scan<'a> {
    root: &'a Root,
    excluded: &'a [PathBuf],
    cancel: &'a AtomicBool,
    progress: &'a Progress<'a>,
    batch: Batch,
    git: Option<PathBuf>,
    /// Top-level repositories are handed to workers instead of probed here.
    jobs: Option<std::sync::mpsc::Sender<PathBuf>>,
    /// Folders visited by every worker, for progress only.
    visited: Option<&'a AtomicU64>,
}

/// A Git marker exists here; the worker decides whether it is valid.
pub fn repository_marker(p: &Path) -> Res<bool> {
    Ok(metadata(&p.join(".git"))?.is_some()
        || (metadata(&p.join("HEAD"))?.is_some_and(|m| m.is_file())
            && metadata(&p.join("objects"))?.is_some_and(|m| m.is_dir())
            && metadata(&p.join("refs"))?.is_some_and(|m| m.is_dir())))
}

fn metadata(path: &Path) -> Res<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Could not inspect a directory entry".into()),
    }
}

// Validate each component before opening a configured root or a gitdir pointer.
fn local_directory(path: &Path) -> Res<()> {
    let mut current = PathBuf::new();
    for part in path.components() {
        use std::path::Component;
        match part {
            Component::Prefix(prefix) => {
                if !matches!(
                    prefix.kind(),
                    std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
                ) {
                    return Err("Unsupported network pointer".into());
                }
                current.push(part);
                continue;
            }
            Component::ParentDir => {
                if !current.pop() {
                    return Err("Invalid pointer".into());
                }
                continue;
            }
            Component::CurDir => continue,
            _ => current.push(part),
        }
        if !metadata(&current)?.is_some_and(|m| m.is_dir() && !linked(&m)) {
            return Err("Linked or unavailable directory".into());
        }
    }
    Ok(())
}

fn pointer(path: &Path, prefix: &str) -> Res<PathBuf> {
    use std::io::Read;
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(32769).read_to_string(&mut text))
        .map_err(|_| "Unreadable Git pointer")?;
    let target = text
        .trim_end_matches(['\r', '\n'])
        .strip_prefix(prefix)
        .ok_or("Invalid Git pointer")?;
    if target.is_empty() || text.len() > 32768 {
        return Err("Invalid Git pointer".into());
    }
    let dir = path.parent().ok_or("Invalid pointer path")?.join(target);
    if !dir.is_absolute() {
        return Err("Unsupported Git pointer".into());
    }
    local_directory(&dir)?;
    let dir = plain_path(&dir)?;
    if locations::sensitive(&dir) {
        return Err("Protected Git directory".into());
    }
    Ok(dir)
}

fn skip(p: &Path) -> bool {
    matches!(
        p.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        ".git"
            | ".svn"
            | ".hg"
            | "node_modules"
            | "vendor"
            | "target"
            | "build"
            | "dist"
            | "fixtures"
            | "fixture"
            | "docs"
            | "documentation"
            | ".venv"
            | "venv"
            | ".next"
            | "__pycache__"
            | ".cache"
            | ".gradle"
            | ".idea"
            | ".vs"
            | "coverage"
            | "out"
    )
}

/// A dot folder below the root, such as `.agents`, `.devenv` or `.vscode`.
fn hidden(p: &Path) -> bool {
    p.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.starts_with('.'))
}

/// Folders that tools generate and fill with downloaded packages: never
/// projects, even when the packages inside carry a README or package.json.
/// Unity's `Library` (with `PackageCache`) next to `ProjectSettings`, any
/// `PackageCache`, and Python or conda environments.
fn generated(p: &Path) -> bool {
    let name = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let file = |rel: &str| fs::symlink_metadata(p.join(rel)).is_ok_and(|m| m.is_file());
    name == "packagecache"
        || (name == "library"
            && p.parent().is_some_and(|u| {
                fs::symlink_metadata(u.join("ProjectSettings/ProjectVersion.txt"))
                    .is_ok_and(|m| m.is_file())
            }))
        || file("pyvenv.cfg")
        || file("conda-meta/history")
}

// Inspect names and types only. Additional conventions are limited to a
// selected root and its immediate children, outside Git boundaries.
fn folder_marker(path: &Path, top_level: bool, cancel: &AtomicBool) -> Res<bool> {
    let plain = |name: &str| -> Res<bool> {
        Ok(metadata(&path.join(name))?.is_some_and(|m| m.is_file() && !linked(&m)))
    };
    if plain("README.md")? {
        return Ok(true);
    }
    if !top_level {
        return Ok(false);
    }
    if (plain(".project")? && plain(".classpath")?)
        || plain("pyproject.toml")?
        || plain("Cargo.toml")?
        || plain("package.json")?
        || plain("go.mod")?
    {
        return Ok(true);
    }
    let mut scripts = 0;
    let mut docs = false;
    let mut requirements = false;
    for entry in fs::read_dir(path).map_err(|_| "Cannot check project markers")? {
        if cancel.load(Ordering::Relaxed) {
            return Err("Scan canceled".into());
        }
        let entry = entry.map_err(|_| "Cannot inspect folder entry")?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !(name.ends_with(".py") || name.ends_with(".md") || name == "requirements.txt") {
            continue;
        }
        if !entry
            .file_type()
            .map_err(|_| "Cannot inspect marker")?
            .is_file()
            || !metadata(&entry.path())?.is_some_and(|m| m.is_file() && !linked(&m))
        {
            continue;
        }
        if name.ends_with(".py") {
            scripts += 1;
        }
        docs |= name.ends_with(".md");
        requirements |= name == "requirements.txt";
        if (scripts > 0 && requirements) || (scripts >= 2 && docs) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn relative(base: &Path, path: &Path) -> Res<String> {
    let rel = path
        .strip_prefix(base)
        .map_err(|_| "Not below parent")?
        .to_str()
        .ok_or("Unsupported filename")?;
    Ok(rel.replace(std::path::MAIN_SEPARATOR, "/"))
}

impl Scan<'_> {
    fn check(&self) -> Res<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("Scan canceled".into())
        } else {
            Ok(())
        }
    }

    fn git(&mut self, dir: &Path, args: &[&str]) -> Res<Output> {
        self.invoke(dir, args, None)
    }
    fn invoke(&mut self, dir: &Path, args: &[&str], input: Option<Vec<u8>>) -> Res<Output> {
        self.check()?;
        let mut cmd = Command::new(self.git.as_ref().ok_or("Git unavailable")?);
        // Resolve executable outside the checkout. Never inherit repository overrides,
        // tracing destinations, credential prompts or a writable index refresh.
        for (key, _) in env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                cmd.env_remove(key);
            }
        }
        cmd.env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap_or(dir))
            .env("LC_ALL", "C")
            .args([
                "--no-pager",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "protocol.allow=never",
                "-c",
                "core.untrackedCache=false",
            ])
            .arg("-C")
            .arg(dir)
            .args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        self.batch.event.counters.git += 1;
        execute(cmd, input, self.cancel)
    }

    fn ignored(&mut self, parent: &Path, children: &[PathBuf]) -> Res<HashSet<PathBuf>> {
        let mut ignored = HashSet::new();
        // NUL-delimited output, literal paths via a leading ./ and no shell.
        for chunk in children.chunks(32) {
            let paths = chunk
                .iter()
                .map(|c| relative(parent, c).map(|s| format!("./{s}")))
                .collect::<Res<Vec<_>>>()?;

            let mut data = paths.join("\0").into_bytes();
            data.push(0);
            let out = self.invoke(parent, &["check-ignore", "-z", "--stdin"], Some(data))?;
            if !matches!(out.status.code(), Some(0 | 1)) || !out.stderr.is_empty() {
                return Err("Git ignore rules unavailable".into());
            }
            let output = String::from_utf8(out.stdout).map_err(|_| "Unsupported ignored path")?;
            for name in output.split_terminator('\0') {
                let i = paths
                    .iter()
                    .position(|p| p == name)
                    .ok_or("Ambiguous ignored path")?;
                ignored.insert(chunk[i].clone());
            }
        }
        Ok(ignored)
    }

    fn commit_time(&mut self, p: &Path, group: &str, oid: &str) -> Res<Option<i64>> {
        if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let key = (group.to_owned(), oid.to_owned());
        if let Some(time) = COMMIT_TIMES
            .lock()
            .ok()
            .and_then(|c| c.times.get(&key).copied())
        {
            return Ok(Some(time));
        }
        // Use the verified object, not a second resolution of a moving HEAD.
        // Replacement objects are disabled for both calls in invoke().
        let out = self.git(p, &["rev-list", "--timestamp", "--max-count=1", oid, "--"])?;
        if !out.status.success() || !out.stderr.is_empty() {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut fields = text.split_whitespace();
        let value = fields.next().and_then(|s| s.parse::<i64>().ok());
        if fields.next() != Some(oid) || fields.next().is_some() {
            return Ok(None);
        }
        if let (Some(time), Ok(mut memo)) = (value, COMMIT_TIMES.lock()) {
            memo.insert(key, time);
        }
        Ok(value)
    }

    fn repository(&mut self, p: &Path, parent: Option<&Candidate>, bare: bool) -> Res<Candidate> {
        let mut args = vec![
            "rev-parse",
            "--absolute-git-dir",
            "--path-format=absolute",
            "--git-common-dir",
            "--is-bare-repository",
        ];
        if !bare {
            args.push("--show-toplevel");
        }
        // A plain HEAD can name an absent object. Peeling requires Git to
        // validate a commit even when its timestamp was previously observed.
        let boundary = args.len();
        args.extend(["--verify", "--quiet", "HEAD^{commit}"]);
        let mut o = self.git(p, &args)?;
        let has_commit = o.status.success() && o.stderr.is_empty();
        if !has_commit {
            // Unborn HEAD, missing history or ambiguous resolution. Preserve
            // only the separately verified repository boundary.
            o = self.git(p, &args[..boundary])?;
            if !o.status.success() {
                return Err("Cannot validate a Git marker".into());
            }
        }
        let t = String::from_utf8(o.stdout).map_err(|_| "Unsupported Git path")?;
        let mut lines: Vec<_> = t.lines().collect();
        let head = if has_commit { lines.pop() } else { None };
        if lines.len() != if bare { 3 } else { 4 }
            || lines[2] != if bare { "true" } else { "false" }
        {
            return Err("Invalid Git boundary".into());
        }
        let id = identity(p)?;
        if identity(Path::new(lines[if bare { 0 } else { 3 }]))? != id {
            return Err("Git top level mismatch".into());
        }
        let group = identity(Path::new(lines[1]))?;
        let mut kind = if bare {
            DiscoveryKind::Bare
        } else if group != identity(Path::new(lines[0]))? {
            DiscoveryKind::Worktree
        } else if parent.is_some() {
            DiscoveryKind::Nested
        } else {
            DiscoveryKind::Git
        };
        if let Some(repo) = parent {
            let rel = relative(&repo.path, p)?;
            let stage = self.git(
                &repo.path,
                &[
                    "--literal-pathspecs",
                    "ls-files",
                    "--stage",
                    "-z",
                    "--",
                    &rel,
                ],
            )?;
            if !stage.status.success() {
                return Err("Cannot check submodule registration".into());
            }
            if stage.stdout.split(|b| *b == 0).any(|line| {
                line.starts_with(b"160000 ")
                    && line.splitn(2, |b| *b == b'\t').nth(1) == Some(rel.as_bytes())
            }) {
                kind = DiscoveryKind::Submodule;
            }
        }
        let commit = match head {
            Some(oid) => self.commit_time(p, &group, oid)?,
            None => None,
        };
        Ok(Candidate {
            id,
            path: p.into(),
            group: Some(group),
            parent: parent.map(|repo| repo.id.clone()),
            kind,
            commit,
        })
    }
    /// Repositories inside `repo`: submodules from its index, and nested
    /// checkouts among the untracked, not ignored folders Git reports (Git
    /// lists a nested repository as one untracked folder and does not enter
    /// it). One or two Git calls per repository, whatever its size.
    fn nested_below(&mut self, repo: &Candidate, level: usize) -> Res<()> {
        if level > MAX_CHILD_DEPTH || repo.kind == DiscoveryKind::Bare {
            return Ok(());
        }
        let mut dirs: Vec<String> = Vec::new();
        if metadata(&repo.path.join(".gitmodules"))?.is_some() {
            let out = self.git(&repo.path, &["ls-files", "-z", "--stage"])?;
            if !out.status.success() {
                return Err("Cannot list submodules".into());
            }
            for line in out.stdout.split(|b| *b == 0) {
                if line.starts_with(b"160000 ") {
                    if let Some(path) = line.splitn(2, |b| *b == b'\t').nth(1) {
                        dirs.push(String::from_utf8_lossy(path).into_owned());
                    }
                }
            }
        }
        if self.root.nested {
            let out = self.git(
                &repo.path,
                &[
                    "ls-files",
                    "-z",
                    "--others",
                    "--directory",
                    "--no-empty-directory",
                    "--exclude-standard",
                ],
            )?;
            if !out.status.success() {
                return Err("Git ignore rules unavailable".into());
            }
            for entry in out.stdout.split(|b| *b == 0) {
                if let Some(dir) = entry.strip_suffix(b"/") {
                    dirs.push(String::from_utf8_lossy(dir).into_owned());
                }
            }
        }
        dirs.sort_unstable();
        dirs.dedup();
        dirs.truncate(MAX_CHILD_DIRS);
        let mut budget = MAX_CHILD_DIRS;
        for rel in dirs {
            self.check()?;
            if rel
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
            {
                continue;
            }
            let path = rel
                .split('/')
                .fold(repo.path.clone(), |p, part| p.join(part));
            if self.below(&path, repo, level, 0, &mut budget).is_err() {
                self.batch.event.counters.skipped += 1;
            }
        }
        Ok(())
    }

    /// One folder Git reported below `repo`: a repository itself, or an
    /// untracked folder that may hold one deeper down.
    fn below(
        &mut self,
        p: &Path,
        repo: &Candidate,
        level: usize,
        depth: usize,
        budget: &mut usize,
    ) -> Res<()> {
        if depth > MAX_CHILD_DEPTH || *budget == 0 {
            return Ok(());
        }
        *budget -= 1;
        self.batch.event.counters.dirs += 1;
        if locations::blocked(p)
            || skip(p)
            || generated(p)
            || self.excluded.iter().any(|e| p.starts_with(e))
            || !metadata(p)?.is_some_and(|m| m.is_dir() && !linked(&m))
        {
            return Ok(());
        }
        if let Some(c) = self.probe(p, Some(repo))? {
            if !self.root.nested && c.kind != DiscoveryKind::Submodule {
                return Ok(());
            }
            self.batch.projects.push(c.clone());
            return self.nested_below(&c, level + 1);
        }
        // An untracked folder Git did not enter: look for a checkout inside.
        let mut children = Vec::new();
        for entry in fs::read_dir(p).map_err(|_| "Cannot enumerate directory")? {
            let child = entry.map_err(|_| "Cannot read directory entry")?;
            if child.file_type().is_ok_and(|t| t.is_dir()) {
                children.push(child.path());
            }
        }
        children.sort_unstable();
        for child in children {
            self.check()?;
            self.below(&child, repo, level, depth + 1, budget)?;
        }
        Ok(())
    }

    fn probe(&mut self, p: &Path, parent: Option<&Candidate>) -> Res<Option<Candidate>> {
        let marker = metadata(&p.join(".git"))?;
        if let Some(m) = marker {
            if linked(&m) || !(m.is_file() || m.is_dir()) {
                return Err("Unsafe Git marker".into());
            }
            let marker = p.join(".git");
            let dir = if m.is_file() {
                pointer(&marker, "gitdir: ")?
            } else {
                marker
            };
            let common = dir.join("commondir");
            if let Some(m) = metadata(&common)? {
                if linked(&m) || !m.is_file() {
                    return Err("Unsafe common Git directory".into());
                }
                pointer(&common, "")?;
            }
            return self.repository(p, parent, false).map(Some);
        }
        if metadata(&p.join("HEAD"))?.is_some_and(|m| m.is_file() && !linked(&m))
            && metadata(&p.join("objects"))?.is_some_and(|m| m.is_dir() && !linked(&m))
            && metadata(&p.join("refs"))?.is_some_and(|m| m.is_dir() && !linked(&m))
        {
            return self.repository(p, parent, true).map(Some);
        }
        Ok(None)
    }

    fn walk(
        &mut self,
        p: &Path,
        parent: Option<&Candidate>,
        depth: usize,
        budget: &mut usize,
        mut folders: bool,
    ) -> Res<()> {
        self.check()?;
        if self.excluded.iter().any(|e| p.starts_with(e)) {
            return Ok(());
        }
        if parent.is_some() {
            if *budget == 0 || depth > MAX_CHILD_DEPTH {
                return Ok(());
            }
            *budget -= 1;
        }
        self.batch.event.counters.dirs += 1;
        let visited = self.visited.map_or(self.batch.event.counters.dirs, |v| {
            v.fetch_add(1, Ordering::Relaxed) + 1
        });
        if visited % 32 == 1 {
            let mut event = self.batch.event.clone();
            event.counters.dirs = visited;
            (self.progress)(event);
        }
        if locations::blocked(p) {
            return Ok(());
        }
        if parent.is_none() {
            if let Some(jobs) = &self.jobs {
                if repository_marker(p)? {
                    self.batch.event.counters.jobs += 1;
                    jobs.send(p.into()).map_err(|_| "Scan workers stopped")?;
                    return Ok(());
                }
            }
        }
        let repo = self.probe(p, parent)?;
        if parent.is_none() && repo.is_none() {
            self.batch.walked.push((p.into(), modified_ms(p)));
        }
        if let Some(c) = &repo {
            if parent.is_some() && !self.root.nested && c.kind != DiscoveryKind::Submodule {
                return Ok(());
            }
            self.batch.projects.push(c.clone());
            if c.kind == DiscoveryKind::Bare
                || (!self.root.nested && metadata(&p.join(".gitmodules"))?.is_none())
            {
                return Ok(());
            }
        } else if parent.is_none() && folders {
            // Continue looking for Git repositories under tools, skills and
            // folder projects, but ignore their descendants' README files.
            if (p != self.root.path && hidden(p))
                || metadata(&p.join("SKILL.md"))?.is_some_and(|m| m.is_file())
            {
                folders = false;
            } else if folder_marker(p, depth <= 1, self.cancel)? {
                folders = false;
                self.batch.projects.push(Candidate {
                    id: identity(p)?,
                    path: p.into(),
                    kind: DiscoveryKind::Folder,
                    ..Default::default()
                });
            }
        }
        if let Some(r) = repo.as_ref() {
            // Ask Git once for what lies below instead of listing every
            // folder and checking each against .gitignore.
            return self.nested_below(r, 0);
        }
        let mut child_budget = MAX_CHILD_DIRS;
        let (parent, depth, budget) = if let Some(r) = repo.as_ref() {
            (Some(r), 0, &mut child_budget)
        } else {
            (parent, depth, budget)
        };
        if parent.is_some() && (depth >= MAX_CHILD_DEPTH || *budget == 0) {
            return Ok(());
        }
        let mut dirs = Vec::new();
        for entry in fs::read_dir(p).map_err(|_| "Cannot enumerate directory")? {
            self.check()?;
            let child = entry.map_err(|_| "Cannot read directory entry")?;
            if !child
                .file_type()
                .map_err(|_| "Cannot inspect entry")?
                .is_dir()
            {
                continue;
            }
            let path = child.path();
            if locations::blocked(&path)
                || skip(&path)
                || generated(&path)
                || self.excluded.iter().any(|e| path.starts_with(e))
            {
                continue;
            }
            if metadata(&path)?.is_some_and(|m| m.is_dir() && !linked(&m)) {
                dirs.push(path);
            }
        }
        dirs.sort_unstable();
        if parent.is_some() {
            dirs.truncate(MAX_CHILD_DIRS);
        }
        let ignored = if let Some(repo) = parent {
            self.ignored(&repo.path, &dirs)?
        } else {
            HashSet::new()
        };
        for child in dirs {
            self.check()?;
            if parent.is_some() && *budget == 0 {
                break;
            }
            if ignored.contains(&child) {
                continue;
            }
            if self
                .walk(&child, parent, depth + 1, budget, folders)
                .is_err()
            {
                self.batch.event.counters.skipped += 1;
            }
        }
        Ok(())
    }

    fn run(&mut self, only_root: bool) -> Res<()> {
        if locations::blocked(&self.root.path) {
            return Err("Protected project root".into());
        }
        let mut parent: Option<Candidate> = None;
        let mut chain: Vec<_> = self.root.path.ancestors().collect();
        chain.reverse();
        for &p in &chain {
            self.check()?;
            let m = metadata(p)?.ok_or("Directory unavailable")?;
            if linked(&m) || !m.is_dir() {
                return Err("Unsafe root path".into());
            }
            if self.excluded.iter().any(|e| p.starts_with(e))
                || p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
            {
                return Ok(());
            }
            // Explicit folders cannot cross any Git boundary, including an
            // ignored path or a malformed pointer. Never follow that pointer.
            if self.root.single && metadata(&p.join(".git"))?.is_some() {
                return Err("Select a folder outside Git repositories".into());
            }
            if let Some(repo) = &parent {
                if self.ignored(&repo.path, &[p.into()])?.contains(p) {
                    return Ok(());
                }
            }
            if p == self.root.path {
                break;
            }
            if let Some(c) = self.probe(p, parent.as_ref())? {
                if c.kind == DiscoveryKind::Bare {
                    return Ok(());
                }
                parent = Some(c);
            }
        }
        if only_root {
            let p = &self.root.path;
            if let Some(repo) = self.probe(p, parent.as_ref())? {
                if self.root.single {
                    return Err("Select a non-Git folder".into());
                }
                self.batch.projects.push(repo);
            } else if parent.is_none()
                && !p.ancestors().any(skip)
                && (self.root.single || (self.root.folders && folder_marker(p, true, self.cancel)?))
            {
                let id = identity(p)?;
                if self.root.single && id != self.root.id {
                    return Err("Selected folder identity changed".into());
                }
                self.batch.projects.push(Candidate {
                    id,
                    path: p.clone(),
                    kind: DiscoveryKind::Folder,
                    ..Default::default()
                });
            }
            return Ok(());
        }
        let folders = self.root.folders && !self.root.path.ancestors().any(skip);
        self.walk(
            &self.root.path,
            parent.as_ref(),
            0,
            &mut { MAX_CHILD_DIRS },
            folders,
        )
    }
}

/// A folder's modification time in milliseconds, or 0 when unreadable.
pub fn modified_ms(p: &Path) -> i64 {
    fs::symlink_metadata(p)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

pub fn scan(
    root: &Root,
    excluded: &[PathBuf],
    cancel: &AtomicBool,
    progress: &Progress<'_>,
) -> Batch {
    scan_streaming(root, excluded, cancel, progress, &|_| {})
}

/// Discover projects below `root`. Repositories are checked by parallel
/// workers and each finished one is passed to `found` straight away, so a
/// caller can show projects before the whole tree is walked.
pub fn scan_streaming(
    root: &Root,
    excluded: &[PathBuf],
    cancel: &AtomicBool,
    progress: &Progress<'_>,
    found: &Found<'_>,
) -> Batch {
    let started = std::time::Instant::now();
    let git_before = git_micros();
    let git = git_executable();
    let visited = AtomicU64::new(0);
    let first = std::sync::OnceLock::<u64>::new();
    let report = |projects: &[Candidate]| {
        if !projects.is_empty() {
            first.get_or_init(|| started.elapsed().as_millis() as u64);
            found(projects);
        }
    };
    let fresh = |jobs| Scan {
        root,
        excluded,
        cancel,
        progress,
        git: git.clone(),
        jobs,
        visited: Some(&visited),
        batch: Batch {
            event: ScanEvent {
                root: root.id.clone(),
                outcome: ScanOutcome::Scanning,
                ..Default::default()
            },
            ..Default::default()
        },
    };
    let mut scan = fresh(None);
    (progress)(scan.batch.event.clone());
    let unavailable = root.path.parent().is_none()
        || !root.path.is_absolute()
        || local_directory(&root.path).is_err()
        || fs::read_dir(&root.path).is_err();
    let (result, results) = if locations::blocked(&root.path) {
        // No traversal even for a directly requested excluded subtree.
        (
            if root.single {
                Err("Protected project root".into())
            } else {
                Ok(())
            },
            vec![],
        )
    } else if unavailable {
        scan.batch.event.outcome = ScanOutcome::Unavailable;
        (Err("Root unavailable".into()), vec![])
    } else if root.single {
        let result = scan.run(true);
        report(&scan.batch.projects);
        (result, vec![])
    } else {
        let (sender, receiver) = std::sync::mpsc::channel::<PathBuf>();
        let receiver = Mutex::new(receiver);
        std::thread::scope(|threads| {
            let workers: Vec<_> = (0..WORKERS)
                .map(|_| {
                    threads.spawn(|| {
                        let mut done = Vec::new();
                        loop {
                            let next = receiver.lock().ok().and_then(|r| r.recv().ok());
                            let Some(path) = next else { break };
                            let mut job = fresh(None);
                            if job
                                .walk(&path, None, 0, &mut { MAX_CHILD_DIRS }, false)
                                .is_err()
                            {
                                job.batch.event.counters.skipped += 1;
                            }
                            report(&job.batch.projects);
                            done.push(job.batch);
                        }
                        done
                    })
                })
                .collect();
            scan.jobs = Some(sender);
            let result = scan.run(false);
            // Dropping the sender lets idle workers finish.
            scan.jobs = None;
            report(&scan.batch.projects);
            let results = workers
                .into_iter()
                .flat_map(|w| w.join().unwrap_or_default())
                .collect::<Vec<_>>();
            (result, results)
        })
    };
    for job in results {
        let counters = &mut scan.batch.event.counters;
        counters.dirs += job.event.counters.dirs;
        counters.git += job.event.counters.git;
        counters.skipped += job.event.counters.skipped;
        if scan.batch.event.message.is_empty() && !job.event.message.is_empty() {
            scan.batch.event.message = job.event.message;
        }
        scan.batch.projects.extend(job.projects);
    }
    let result = result.and_then(|()| {
        if root.single && scan.batch.projects.is_empty() {
            return Err("Selected folder is excluded".into());
        }
        Ok(())
    });
    if root.single && scan.batch.projects.is_empty() {
        // The one project no longer qualifies (for example it is now inside
        // a Git repository): nothing this pass saw is current.
        scan.batch.event.outcome = ScanOutcome::Unavailable;
    }
    scan.batch.projects.sort_by(|a, b| a.path.cmp(&b.path));
    let event = &mut scan.batch.event;
    if let Err(message) = result {
        event.message = message;
    }
    if cancel.load(Ordering::Relaxed) {
        event.outcome = ScanOutcome::Canceled;
        event.message = "Scan canceled".into();
    } else if event.outcome == ScanOutcome::Scanning {
        event.outcome = if event.message.is_empty() {
            ScanOutcome::Complete
        } else {
            ScanOutcome::Partial
        };
    }
    let counters = &mut event.counters;
    counters.workers = if root.single { 1 } else { WORKERS as u64 };
    counters.projects = scan.batch.projects.len() as u64;
    counters.folders = scan
        .batch
        .projects
        .iter()
        .filter(|c| c.kind == DiscoveryKind::Folder)
        .count() as u64;
    counters.repositories = counters.projects - counters.folders;
    counters.first_ms = first.get().copied().unwrap_or_default();
    counters.git_ms = (git_micros() - git_before) / 1000;
    counters.total_ms = started.elapsed().as_millis() as u64;
    scan.batch
}

/// Reapply the explicit folder selection rules without enabling recursive discovery.
pub fn revalidate_single(c: &Candidate) -> Res<()> {
    if c.kind != DiscoveryKind::Folder || c.group.is_some() || c.parent.is_some() {
        return Err("Expected an individual folder project".into());
    }
    let root = Root {
        id: c.id.clone(),
        path: c.path.clone(),
        single: true,
        ..Root::default()
    };
    let batch = scan(&root, &[], &AtomicBool::new(false), &|_| {});
    if batch.event.outcome != ScanOutcome::Complete {
        return Err(batch.event.message);
    }
    Ok(())
}

/// Internal, read-only Git adapter. Never expose arguments over IPC.
pub fn plumbing(dir: &Path, args: &[&str], input: Option<Vec<u8>>) -> Res<Output> {
    if !matches!(
        args,
        ["ls-files", "--stage", "-z"]
            | ["ls-tree", "-rz", "--name-only", "HEAD", "--"]
            | ["ls-tree", "-rz", "HEAD", "--"]
            | ["rev-list", "--objects", "--all", "HEAD", "--"]
            | ["cat-file", "--batch"]
            | [
                "cat-file",
                "--batch-all-objects",
                "--batch-check=%(objectname)" | "--batch-check=%(objecttype) %(objectname)"
            ]
            | ["rev-list", "--objects", "--no-object-names", "--all", "--"]
            | [
                "rev-list",
                "--objects",
                "--no-object-names",
                "--branches",
                "--tags",
                "--"
            ]
            | [
                "config",
                "--local",
                "--no-includes",
                "--null",
                "--get-regexp",
                r"^remote\."
            ]
            | ["ls-files", "-v", "-z"]
            | ["ls-files", "--others", "--exclude-standard", "-z"]
            | ["rev-parse", "--is-inside-work-tree"]
            // Commits no remote has: history an archive would not hold.
            | ["rev-list", "--count", "HEAD", "--branches", "--not", "--remotes"]
            | ["fsck", "--full", "--no-dangling", "--no-progress"]
            | ["for-each-ref", "--format=%(objectname) %(refname)"]
            | [
                "config",
                "--local",
                "--no-includes",
                "--name-only",
                "--list",
                "-z"
            ]
            | ["ls-files", "--cached", "--stage", "--debug", "-z"]
            | ["rev-parse", "--verify", "--quiet", "HEAD"]
            | ["rev-parse", "--is-shallow-repository"]
            | [
                "rev-list",
                "--timestamp",
                "--max-count=100001",
                "--branches",
                "--"
            ]
            | [
                "rev-list",
                "--timestamp",
                "--max-count=100001",
                "HEAD",
                "--branches",
                "--"
            ]
            | ["symbolic-ref", "--quiet", "HEAD"]
            | [
                "diff-index",
                "--cached",
                "--quiet",
                "--no-ext-diff",
                "--no-textconv",
                "HEAD",
                "--"
            ]
            | ["check-ignore", "-z", "--stdin"]
            | [
                "check-ignore",
                "--no-index",
                "--verbose",
                "--non-matching",
                "--stdin",
                "-z"
            ]
            | [
                "-c",
                "core.excludesFile=/dev/null",
                "check-ignore",
                "--no-index",
                "--verbose",
                "--non-matching",
                "--stdin",
                "-z"
            ]
    ) {
        return Err("Unsupported Git evidence request".into());
    }
    if args == ["cat-file", "--batch"] {
        let ids = input
            .as_deref()
            .and_then(|b| b.strip_suffix(b"\n"))
            .ok_or("Missing object IDs")?;
        if ids.len() > 1024 * 1024
            || !ids
                .split(|&b| b == b'\n')
                .all(|s| matches!(s.len(), 40 | 64) && s.iter().all(u8::is_ascii_hexdigit))
        {
            return Err("Expected full object IDs".into());
        }
    }
    let root = Root::default();
    let cancel = AtomicBool::new(false);
    let git = git_executable();
    let mut s = Scan {
        root: &root,
        excluded: &[],
        cancel: &cancel,
        progress: &|_| {},
        git,
        jobs: None,
        visited: None,
        batch: Batch::default(),
    };
    s.invoke(dir, args, input)
}

fn git_executable() -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(if cfg!(windows) { "git.exe" } else { "git" }))
        .find(|p| p.is_file())
}

/// Recheck only the selected boundary and its ancestors. A stale candidate cannot
/// silently become a different repository or a newly ignored nested checkout.
pub fn revalidate(c: &Candidate) -> Res<()> {
    local_directory(&c.path)?;
    let root = Root {
        path: c.path.clone(),
        folders: c.kind == DiscoveryKind::Folder,
        nested: true,
        ..Root::default()
    };
    let cancel = AtomicBool::new(false);
    let mut s = Scan {
        root: &root,
        excluded: &[],
        cancel: &cancel,
        progress: &|_| {},
        git: git_executable(),
        jobs: None,
        visited: None,
        batch: Batch::default(),
    };
    s.run(true)?;
    let live = s
        .batch
        .projects
        .first()
        .ok_or("Project no longer visible. Refresh the catalog.")?;
    if live.id != c.id || live.kind != c.kind || live.group != c.group || live.parent != c.parent {
        return Err("Checkout identity changed. Refresh the catalog.".into());
    }
    Ok(())
}

// Drain both output pipes while writing NUL-delimited paths. A pathological
// index or rule must not exhaust memory or make a truncated list look complete.
fn capture(pipe: impl io::Read, limit: u64) -> Res<Vec<u8>> {
    use io::Read;
    let mut data = Vec::new();
    pipe.take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Cannot read Git output")?;
    if data.len() as u64 > limit {
        return Err("Git evidence exceeds the output limit".into());
    }
    Ok(data)
}

static GIT_INVOCATIONS: AtomicU64 = AtomicU64::new(0);
static GIT_MICROS: AtomicU64 = AtomicU64::new(0);
/// Process-wide time spent waiting for Git, in microseconds.
pub fn git_micros() -> u64 {
    GIT_MICROS.load(Ordering::Relaxed)
}
/// Process-wide attempts, including failed starts and concurrently running scans.
pub fn git_invocations() -> u64 {
    GIT_INVOCATIONS.load(Ordering::Relaxed)
}

fn execute(mut cmd: Command, input: Option<Vec<u8>>, cancel: &AtomicBool) -> Res<Output> {
    GIT_INVOCATIONS.fetch_add(1, Ordering::Relaxed);
    use std::{
        io::Write,
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Git unavailable")?;
    let stdout = child.stdout.take().ok_or("No Git output")?;
    let stderr = child.stderr.take().ok_or("No Git diagnostics")?;
    // The reader reports end of output at once, so a finished Git process is
    // collected without waiting for a sleep tick (about 15 ms on Windows).
    let (closed, done) = std::sync::mpsc::channel();
    let reader = thread::spawn(move || {
        let data = capture(stdout, 64 * 1024 * 1024);
        let _ = closed.send(());
        data
    });
    let errors = thread::spawn(move || capture(stderr, 256 * 1024));
    let writer = child
        .stdin
        .take()
        .zip(input)
        .map(|(mut pipe, data)| thread::spawn(move || pipe.write_all(&data)));
    let start = Instant::now();
    let limit = Duration::from_secs(30);
    let mut output_closed = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !cancel.load(Ordering::Relaxed) && start.elapsed() < limit => {
                if output_closed {
                    thread::sleep(Duration::from_millis(1));
                } else {
                    output_closed = done.recv_timeout(Duration::from_millis(50)).is_ok();
                }
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Git interrupted or timed out".into());
            }
        }
    };
    GIT_MICROS.fetch_add(start.elapsed().as_micros() as u64, Ordering::Relaxed);
    if let Some(writer) = writer {
        writer
            .join()
            .map_err(|_| "Git input worker failed")?
            .map_err(|_| "Git input failed")?;
    }
    Ok(Output {
        status,
        stdout: reader.join().map_err(|_| "Git worker failed")??,
        stderr: errors.join().map_err(|_| "Git worker failed")??,
    })
}

#[cfg(test)]
mod evidence_tests {
    use super::*;
    #[test]
    fn output_limits_reject_truncation() {
        assert_eq!(capture(&b"abcd"[..], 4).unwrap(), b"abcd");
        assert!(capture(&b"abcde"[..], 4).is_err());
    }
    #[test]
    fn only_fixed_evidence_requests_are_allowed() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(plumbing(
            tmp.path(),
            &["symbolic-ref", "HEAD", "refs/heads/unexpected"],
            None
        )
        .is_err());
        assert!(plumbing(tmp.path(), &["rev-list", "--output=test", "HEAD"], None).is_err());
    }
}

mod git_signals;
pub use git_signals::{signals, signals_with_history};

/// Domain-separated MAC for a local, backend-generated removal receipt.
pub fn receipt_tag(key: &[u8; 32], data: &str) -> String {
    git_signals::fingerprint(key, &format!("removal-v1\0{data}"))
}
