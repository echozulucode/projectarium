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
}

pub(super) fn revision(path: &Path) -> Res<Revision> {
    let marker = path.join(".git");
    let m = fs::symlink_metadata(&marker).map_err(err)?;
    if linked(&m) || !m.is_dir() {
        return Err("External or linked Git directory".into());
    }
    for name in [
        "index.lock",
        "commondir",
        "objects/info/alternates",
        "sharedindex.lock",
    ] {
        match fs::symlink_metadata(marker.join(name)) {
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
        index: format!("{:x}", Sha256::digest(index.stdout)),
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
            let mut project = ProjectPreview {
                id: c.id.clone(),
                path: c.path.clone(),
                head: None,
                index_stamp: None,
                inspection: Inspection::default(),
            };
            match self.inspect_live(c, mode) {
                Ok((stamp, inspection)) => {
                    project.head = stamp.head;
                    project.index_stamp = Some(stamp.index);
                    project.inspection = inspection;
                }
                Err(reason) => project.inspection.blockers.push(reason),
            }
            projects.push(project);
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

    fn inspect_live(&self, c: &Candidate, mode: PreviewMode) -> Res<(Revision, Inspection)> {
        self.inspect_inventory(c, mode, &mut |_| None)
    }
    pub(super) fn inspect_inventory(
        &self,
        c: &Candidate,
        mode: PreviewMode,
        sizes: &mut dyn FnMut(&str) -> Option<u64>,
    ) -> Res<(Revision, Inspection)> {
        if !matches!(c.kind, DiscoveryKind::Git | DiscoveryKind::Nested) {
            return Err("Preview requires an independent Git checkout. Folder projects, bare repositories, linked worktrees and submodules are protected.".into());
        }
        self.live(c)?;
        let before = revision(&c.path)?;
        let mut report = preview::inspect_with_sizes(c, mode, sizes)?;
        self.live(c)?;
        if revision(&c.path)? != before {
            return Err("HEAD or tracked index changed during inspection. Retry.".into());
        }
        // Both scopes work without a first commit; tracked and staged
        // files are still taken from the index.
        if before.head.is_none() && !policy::initial(&c.path) {
            report.blockers.push("Git history or staged files could not be verified. Check the repository for missing or unexpected objects.".into());
        }
        match fs::symlink_metadata(c.path.join(".git/worktrees")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => report
                .blockers
                .push("Shared or inaccessible worktree metadata. Preserve checkout.".into()),
        }
        Ok((before, report))
    }
}
