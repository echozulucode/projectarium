//! Ephemeral evidence only. No manifest import, approval, or execution path.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    time::{SystemTime, UNIX_EPOCH},
};

const SNAPSHOT_SECONDS: i64 = 900;
const MAX_BATCH: usize = 32;
/// Cleanup inspects larger selections in chunks of `MAX_BATCH`. Each chunk is
/// an ordinary bounded snapshot; the merged plan is only a container.
pub(super) const MAX_CLEANUP: usize = 1000;

pub(super) fn now() -> Res<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_secs() as i64)
}

#[derive(PartialEq)]
pub(super) struct Revision {
    pub(super) head: Option<String>,
    pub(super) index: String,
    /// The `ls-files --stage -z` output behind `index`. Shared only with
    /// checks inside the same live inspection boundary (PA-I58); every
    /// boundary and every mutation reads the index again.
    pub(super) listing: Vec<u8>,
}

/// How long a Git lock file must sit untouched before it counts as left
/// behind by a crashed or killed Git process rather than one still running.
pub(crate) const STALE_LOCK_SECONDS: u64 = 3600;

/// A Git lock file that a crashed process left behind: a plain file not
/// modified for an hour. Git itself refuses to run until it is removed, but
/// nothing is writing the index. A recent, linked or unreadable lock is live.
pub(crate) fn stale_lock(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_file()
            && !linked(&m)
            && m.modified().is_ok_and(|t| {
                t.elapsed()
                    .is_ok_and(|age| age.as_secs() >= STALE_LOCK_SECONDS)
            })
    })
}

pub(super) fn revision(path: &Path) -> Res<Revision> {
    // A folder without Git tracks nothing (PA-I72).
    let Some(dirs) = preview::git_dirs(path)? else {
        return Ok(Revision {
            head: None,
            index: format!("{:x}", Sha256::digest(b"")),
            listing: vec![],
        });
    };
    for (base, name) in [
        (&dirs.own, "index.lock"),
        (&dirs.own, "commondir"),
        (&dirs.common, "objects/info/alternates"),
        (&dirs.own, "sharedindex.lock"),
    ] {
        // A linked worktree names its shared folder by design.
        if name == "commondir" && dirs.own != dirs.common {
            continue;
        }
        if name.ends_with(".lock") && stale_lock(&base.join(name)) {
            continue;
        }
        match fs::symlink_metadata(base.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => {
                return Err(format!(
                    "Shared, locked or inaccessible Git metadata ({name})"
                ))
            }
        }
    }
    let head = discovery::plumbing(path, &["rev-parse", "--verify", "--quiet", "HEAD"], None)?;
    let head = match head.status.code() {
        Some(0) if head.stderr.is_empty() => Some(
            String::from_utf8(head.stdout)
                .map_err(err)?
                .trim()
                .to_owned(),
        ),
        Some(1) if head.stderr.is_empty() => None,
        _ => return Err("Could not establish HEAD".into()),
    };
    let index = discovery::plumbing(path, &["ls-files", "--stage", "-z"], None)?;
    if !index.status.success() || !index.stderr.is_empty() {
        return Err("Could not verify the tracked index".into());
    }
    Ok(Revision {
        head,
        index: format!("{:x}", Sha256::digest(&index.stdout)),
        listing: index.stdout,
    })
}

impl Catalog {
    pub(super) fn individual(&self, c: &Candidate) -> Res<bool> {
        Ok(c.kind == DiscoveryKind::Folder
            && self
                .configured()?
                .iter()
                .any(|r| r.single && r.id == c.id && r.path == c.path))
    }
    pub(super) fn live(&self, c: &Candidate) -> Res<()> {
        if self.folder(&c.id)? != c.path {
            return Err("Catalog path changed. Refresh first.".into());
        }
        if SharedPaths::configured().contains(&c.path) {
            return Err("Checkout lies inside configured cache storage".into());
        }
        if self.individual(c)? {
            return discovery::revalidate_single(c);
        }
        discovery::revalidate(c)
    }
    pub fn output_bytes(&self, id: &str, canceled: impl Fn() -> bool) -> Res<u64> {
        self.output_bytes_with(id, false, canceled)
    }
    /// Apparent size of recognized build folders, reused while the project
    /// is unchanged (see `analysis`).
    pub fn output_bytes_with(
        &self,
        id: &str,
        force: bool,
        canceled: impl Fn() -> bool,
    ) -> Res<u64> {
        let c = self.detail(id)?.project.candidate;
        if self.folder(&c.id)? != c.path {
            return Err("Catalog path changed. Refresh first.".into());
        }
        self.analyzed(
            &c,
            "output",
            force,
            |_| true,
            || {
                self.live(&c)?;
                let bytes = preview::output_bytes(&c, &canceled)?;
                self.live(&c)?;
                Ok(bytes)
            },
        )
    }

    pub fn assess(&self, id: &str, months: u32) -> Res<Activity> {
        if !(1..=120).contains(&months) {
            return Err("Choose 1 to 120 calendar months".into());
        }
        let c = self.detail(id)?.project.candidate;
        self.live(&c)?;
        let report = if self.individual(&c)? {
            activity::assess_individual(&c, months, now()?)?
        } else {
            activity::assess(&c, months, now()?)?
        };
        self.live(&c)?;
        Ok(report)
    }

    pub fn preview(&self, ids: Vec<String>, mode: PreviewMode) -> Res<PreviewPlan> {
        self.preview_with_progress(ids, mode, |_, _, _| {})
    }

    pub fn preview_with_progress(
        &self,
        ids: Vec<String>,
        mode: PreviewMode,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<PreviewPlan> {
        if ids.is_empty() || ids.len() > MAX_BATCH {
            return Err(format!("Select 1 to {MAX_BATCH} checkouts"));
        }
        let mut seen = HashSet::new();
        let candidates = ids
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .map(|id| self.detail(&id).map(|d| d.project.candidate))
            .collect::<Res<Vec<_>>>()?;
        let checked = now()?;
        let mut projects = Vec::new();
        for (n, c) in candidates.iter().enumerate() {
            progress(n + 1, candidates.len(), &c.id);
            projects.push(self.project_preview(c, mode).0);
        }
        let mut plan = PreviewPlan {
            version: 1,
            operation_id: String::new(),
            checked,
            expires: checked + SNAPSHOT_SECONDS,
            mode,
            projects,
        };
        if now()? >= plan.expires {
            return Err("Preview expired while inspecting. Select fewer checkouts.".into());
        }
        // Content-addressed copy. Callers can only request a new snapshot by ID.
        plan.operation_id = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&plan).map_err(err)?)
        );
        Ok(plan)
    }
    /// One snapshot for any cleanup selection up to `MAX_CLEANUP` checkouts.
    /// Progress counts across the whole selection, not per chunk.
    pub(super) fn preview_chunks(
        &self,
        ids: Vec<String>,
        mode: PreviewMode,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<PreviewPlan> {
        let mut seen = HashSet::new();
        let ids = ids
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect::<Vec<_>>();
        if ids.is_empty() || ids.len() > MAX_CLEANUP {
            return Err(format!("Select 1 to {MAX_CLEANUP} checkouts"));
        }
        let total = ids.len();
        let mut merged: Option<PreviewPlan> = None;
        for (n, chunk) in ids.chunks(MAX_BATCH).enumerate() {
            let offset = n * MAX_BATCH;
            let part = self.preview_with_progress(chunk.to_vec(), mode, |i, _, id| {
                progress(offset + i, total, id)
            })?;
            match &mut merged {
                None => merged = Some(part),
                Some(plan) => {
                    plan.checked = plan.checked.min(part.checked);
                    plan.expires = plan.expires.min(part.expires);
                    plan.projects.extend(part.projects);
                }
            }
        }
        let mut plan = merged.ok_or("Nothing to inspect")?;
        if total > MAX_BATCH {
            plan.operation_id = String::new();
            plan.operation_id = format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&plan).map_err(err)?)
            );
        }
        Ok(plan)
    }

    /// One live inspection of one checkout. A failure becomes a blocker.
    /// Also returns the index listing that the inspection's closing bracket
    /// verified, for checks that follow within the same boundary only.
    fn project_preview(
        &self,
        c: &Candidate,
        mode: PreviewMode,
    ) -> (ProjectPreview, Option<Vec<u8>>) {
        let mut project = ProjectPreview {
            id: c.id.clone(),
            path: c.path.clone(),
            head: None,
            index_stamp: None,
            inspection: Inspection::default(),
        };
        let mut listing = None;
        match self.inspect_inventory(c, mode, &mut |_| None) {
            Ok((stamp, inspection)) => {
                project.head = stamp.head;
                project.index_stamp = Some(stamp.index);
                project.inspection = inspection;
                listing = Some(stamp.listing);
            }
            Err(reason) => project.inspection.blockers.push(reason),
        }
        (project, listing)
    }

    /// The same report as `preview` for one checkout, with its boundary
    /// evidence. Used by confirmation for the preflight and per-item checks.
    pub(super) fn live_preview(
        &self,
        id: &str,
        mode: PreviewMode,
    ) -> Res<(ProjectPreview, Option<Vec<u8>>)> {
        let c = self.detail(id)?.project.candidate;
        Ok(self.project_preview(&c, mode))
    }
    pub(super) fn inspect_inventory(
        &self,
        c: &Candidate,
        mode: PreviewMode,
        sizes: &mut dyn FnMut(&str) -> Option<u64>,
    ) -> Res<(Revision, Inspection)> {
        if !preview::cleanable(c.kind) {
            return Err("A bare repository has no working files to clean.".into());
        }
        if c.kind == DiscoveryKind::Folder && inside_git(&c.path) {
            return Err("Folder lies inside another Git repository".into());
        }
        self.live(c)?;
        let before = revision(&c.path)?;
        // The tracked set comes from the opening bracket's index read; the
        // closing bracket below proves the index did not change meanwhile.
        let mut report = preview::inspect_with_index(c, mode, sizes, Some(&before.listing))?;
        self.live(c)?;
        if revision(&c.path)? != before {
            return Err("HEAD or tracked index changed during inspection. Retry.".into());
        }
        // Both scopes work without a first commit; tracked and staged
        // files are still taken from the index.
        if before.head.is_none() && !policy::unborn(&c.path, true) {
            report.blockers.push("Git history or staged files could not be verified. Check the repository for missing or unexpected objects.".into());
        }
        if let Some(blocker) = worktree_blocker(&c.path) {
            report.blockers.push(blocker);
        }
        Ok((before, report))
    }
}

/// Linked worktrees share this checkout's `.git` but have their own working
/// trees, which Clean and Deep clean never enter. Block only when a
/// registered worktree lies inside this checkout, or when the registration
/// cannot be read. A stale registration whose folder is elsewhere (Git
/// reports it as prunable) does not block. The `.git` folder itself is never
/// offered, and nested `.git` files stay protected separately.
pub(crate) fn worktree_blocker(checkout: &Path) -> Option<String> {
    const SHARED: &str = "Shared or inaccessible worktree metadata. Preserve checkout.";
    let dir = checkout.join(".git/worktrees");
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Ok(m) if m.is_dir() && !linked(&m) => (),
        _ => return Some(SHARED.into()),
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return Some(SHARED.into());
    };
    let inside = |p: &Path| {
        let key = |p: &Path| {
            p.components()
                .filter(|c| !matches!(c, std::path::Component::CurDir))
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect::<Vec<_>>()
        };
        key(p).starts_with(&key(checkout))
    };
    for (n, entry) in entries.enumerate() {
        if n >= 256 {
            return Some(SHARED.into());
        }
        let Ok(entry) = entry else {
            return Some(SHARED.into());
        };
        let admin = entry.path();
        let Ok(meta) = fs::symlink_metadata(&admin) else {
            return Some(SHARED.into());
        };
        if !meta.is_dir() || linked(&meta) {
            return Some(SHARED.into());
        }
        let Ok(pointer) = fs::read_to_string(admin.join("gitdir")) else {
            return Some(SHARED.into());
        };
        let pointer = PathBuf::from(pointer.trim());
        if pointer.as_os_str().is_empty()
            || pointer
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Some(SHARED.into());
        }
        // Git writes an absolute path. One from another system (`/home/...`
        // on Windows) is rooted on this checkout's drive; a relative one is
        // relative to the registration folder.
        let pointer = if pointer.is_absolute() {
            pointer
        } else if pointer.has_root() {
            match checkout.components().next() {
                Some(prefix @ std::path::Component::Prefix(_)) => {
                    Path::new(prefix.as_os_str()).join(&pointer)
                }
                _ => pointer,
            }
        } else {
            admin.join(&pointer)
        };
        let folder = pointer.parent().unwrap_or(&pointer);
        let real = fs::canonicalize(folder)
            .ok()
            .map(|p| plain_path(&p).unwrap_or(p));
        // A worktree inside this checkout is fine while its `.git` file
        // is in place: the walk stops there as a repository boundary and
        // never offers anything in it (PA-I72). A registration whose
        // folder is missing is stale and points at nothing to protect.
        let marked = |f: &Path| {
            fs::symlink_metadata(f.join(".git")).is_ok_and(|m| m.is_file() && !linked(&m))
        };
        let present = fs::symlink_metadata(folder).is_ok();
        if (inside(folder) || real.as_deref().is_some_and(inside)) && present && !marked(folder) {
            return Some(
                "A linked worktree is registered inside this checkout. Preserve checkout.".into(),
            );
        }
        if real.is_none() && fs::symlink_metadata(folder).is_ok() {
            // It exists but cannot be resolved: its location is unknown.
            return Some(SHARED.into());
        }
    }
    None
}

/// A folder project whose ancestors hold a `.git`: its files may belong to
/// that repository, so it is left to that repository's cleanup.
pub(crate) fn inside_git(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .any(|a| fs::symlink_metadata(a.join(".git")).is_ok())
}
