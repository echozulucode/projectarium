//! Backend-only, one-shot plans. No path, receipt or inspection is accepted as input.
use super::*;
mod absent;
mod inventory;
mod receipts;
use crate::{
    evidence::now,
    quarantine::{self, Stamp},
};
pub(crate) use inventory::saved_totals;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Mutex,
};
use uuid::Uuid;

/// A review can list up to 100,000 entries (R6.1); every one it lists can be
/// confirmed together (PA-I72: a 4,118-item Deep clean could not).
const MAX_FILES: usize = 100_000;

// Bound simultaneous Git processes and retain the caller's order. Only
// independent, read-only inspections are parallel. Mutations stay sequential.
fn inspect_batch<T: Send>(ids: &[String], inspect: impl Fn(&str) -> Res<T> + Sync) -> Res<Vec<T>> {
    if ids.len() <= 1 {
        return ids.iter().map(|id| inspect(id)).collect();
    }
    std::thread::scope(|s| {
        let tasks = ids
            .iter()
            .map(|id| s.spawn(|| inspect(id)))
            .collect::<Vec<_>>();
        tasks
            .into_iter()
            .map(|t| t.join().map_err(|_| "Inspection worker stopped")?)
            .collect()
    })
}
const REVIEW_WORKERS: usize = 4;
/// How long a draft is used as-is. After that, confirming rebuilds it
/// silently; the user is asked again only if a selected item changed.
const DRAFT_SECONDS: i64 = 300;
/// Bound for one confirmed run once every selected item was revalidated.
/// Each item is still revalidated again immediately before it is touched.
const APPLY_SECONDS: i64 = 3600;
/// Prefix for errors that mean "inspect again and show what changed".
pub const CHANGED: &str = "Something changed since this review opened.";
// A persistent, user-owned veto, independent of Git, ignore rules and the index.
// Never open marker contents or follow a marker link.
pub(super) fn check_keep(directory: &Path) -> Res<()> {
    for parent in directory.ancestors() {
        match fs::symlink_metadata(parent.join(".projectarium-keep")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Ok(_) => {
                return Err("Protected by .projectarium-keep. Files must stay in place.".into())
            }
            Err(_) => return Err("Cannot verify .projectarium-keep protection".into()),
        }
    }
    Ok(())
}

fn nonce() -> String {
    Uuid::new_v4().simple().to_string()
}

#[derive(Default)]
/// The active draft, and the other scope's draft for the same projects so
/// the desktop can switch between Clean and Deep clean without inspecting
/// again. Lock order: active, then standby.
pub(super) struct Session(
    Mutex<Option<Pending>>,
    Mutex<Option<Pending>>,
    Mutex<Option<SimulatedBin>>,
    inventory::Cache,
);

/// Test seam: Rust tests stand in for the Recycle Bin so they never touch
/// the real one. The desktop never sets this.
#[derive(Clone)]
enum SimulatedBin {
    Folder(PathBuf),
    Refuse,
}

struct Pending {
    plan: CleanupOptions,
    // Entries from the renderer are never trusted, even if an ID is known.
    files: BTreeMap<String, Choice>,
    reports: BTreeMap<String, ProjectPreview>,
    phrase: Option<String>,
    deleting: bool,
    absent: Vec<CleanupEntry>,
    /// Selected entries the live check no longer offers, with the reason.
    /// Reported on their own; they never stop the rest (PA-I72).
    unavailable: Vec<(CleanupEntry, String)>,
    directory: PathBuf,
    tracked_folders: BTreeMap<CheckoutId, (PathBuf, String)>,
}

/// A confirmed cleanup waiting to run: the review it was accepted from,
/// bound to a live check. Opaque outside the catalog (R6.36).
pub struct AcceptedCleanup(Pending);
impl AcceptedCleanup {
    pub fn operation_id(&self) -> &str {
        &self.0.plan.operation_id
    }
    pub fn mode(&self) -> PreviewMode {
        self.0.plan.mode
    }
    /// The projects it touches, with their folders.
    pub fn projects(&self) -> Vec<(CheckoutId, PathBuf)> {
        self.0
            .reports
            .iter()
            .map(|(id, r)| (id.clone(), r.path.clone()))
            .collect()
    }
    /// Bytes the accepted items held when reviewed.
    pub fn bytes(&self) -> u64 {
        self.0.plan.entries.iter().map(|e| e.bytes).sum()
    }
    pub fn items(&self) -> usize {
        self.0.plan.entries.len() + self.0.absent.len()
    }
}

#[derive(Clone)]
struct Choice {
    relative: String,
    stamp: Evidence,
}

#[derive(Clone, PartialEq, Hash)]
enum Evidence {
    File(Stamp),
    Directory(trees::Tree),
}

fn revision_hint(evidence: &Evidence) -> String {
    // Stable across launches of the same inventory format. Used only to
    // carry a selection over to independently rebuilt, live evidence.
    use sha2::{Digest, Sha256};
    use std::hash::{Hash, Hasher};
    #[derive(Default)]
    struct Fingerprint(Sha256);
    impl Hasher for Fingerprint {
        fn write(&mut self, bytes: &[u8]) {
            self.0.update(bytes);
        }
        fn finish(&self) -> u64 {
            u64::from_le_bytes(self.0.clone().finalize()[..8].try_into().unwrap())
        }
    }
    let mut fingerprint = Fingerprint::default();
    evidence.hash(&mut fingerprint);
    format!("{:x}", fingerprint.0.finalize())
}

// Offer only a folder containing a tracked blocker observed by this draft.
// No caller-provided relative path is accepted.
fn tracked_relative(report: &ProjectPreview) -> Option<String> {
    report.inspection.items.iter().find_map(|item| {
        if item.group == "protected" && item.reason == "Tracked by Git" {
            Some(item.path.clone())
        } else {
            item.reason
                .strip_prefix("Tracked file inside the environment: ")
                .map(String::from)
        }
    })
}

fn tracked_parent(report: &ProjectPreview) -> Option<(PathBuf, String)> {
    let relative = tracked_relative(report)?;
    let file = report.path.join(relative);
    let path = file.parent()?.components().collect::<PathBuf>();
    if !path.starts_with(&report.path)
        || path == report.path
        || locations::sensitive(&path)
        || locations::inventory_only(&path)
    {
        return None;
    }
    let identity = checked_directory(&path).ok()?;
    Some((path, identity))
}

/// Paths in the index and, once there is a commit, in HEAD. `listing` is
/// the index read by the live inspection this check belongs to; HEAD's
/// tree is always read here.
fn tracked(path: &Path, committed: bool, listing: Option<&[u8]>) -> Res<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    if preview::git_dirs(path)?.is_none() {
        return Ok(paths);
    }
    for args in [
        &["ls-files", "--stage", "-z"][..],
        &["ls-tree", "-rz", "--name-only", "HEAD", "--"][..],
    ] {
        if !committed && args[0] == "ls-tree" {
            continue;
        }
        let fresh;
        let data = match listing.filter(|_| args[0] == "ls-files") {
            Some(listing) => listing,
            None => {
                let out = discovery::plumbing(path, args, None)?;
                if !out.status.success() || !out.stderr.is_empty() {
                    return Err("Cannot establish tracked paths".into());
                }
                fresh = out.stdout;
                &fresh
            }
        };
        let data = std::str::from_utf8(data).map_err(|_| "Unsupported tracked path encoding")?;
        for record in data.split_terminator('\0') {
            let path = if args[0] == "ls-files" {
                let (header, path) = record.split_once('\t').ok_or("Invalid index")?;
                // A submodule entry is a tracked path: nothing at or below
                // it is ever removed (overlaps_tracked). Conflicts refuse.
                if !header.ends_with(" 0") {
                    return Err("Conflicts are protected".into());
                }
                path
            } else {
                record
            };
            if path.contains(['~', ':', '\\'])
                || path.split('/').any(|part| part.ends_with(['.', ' ']))
            {
                return Err("Ambiguous tracked Windows path".into());
            }
            if paths.len() > 100_000 {
                return Err("Tracked path limit exceeded".into());
            }
            paths.insert(path.to_lowercase());
        }
    }
    Ok(paths)
}

fn overlaps_tracked(tracked: &BTreeSet<String>, path: &str) -> bool {
    let key = path.to_lowercase();
    let prefix = format!("{key}/");
    tracked.contains(&key)
        || key
            .match_indices('/')
            .any(|(i, _)| tracked.contains(&key[..i]))
        || tracked
            .range(prefix.clone()..)
            .next()
            .is_some_and(|p| p.starts_with(&prefix))
}

fn expiration(plan: &CleanupOptions) -> Res<()> {
    if now()? >= plan.expires {
        return Err("Review expired".into());
    }
    Ok(())
}

impl Catalog {
    pub fn tracked_folder(&self, operation: &str, id: &str) -> Res<PathBuf> {
        self.activate(operation)?;
        let (path, expected) = {
            let lock = self.actions.0.lock().map_err(|_| "Review unavailable")?;
            let pending = lock
                .as_ref()
                .filter(|p| p.plan.operation_id == operation)
                .ok_or("Review changed. Recheck before opening.")?;
            expiration(&pending.plan)?;
            pending
                .tracked_folders
                .get(id)
                .cloned()
                .ok_or("No tracked folder available")?
        };
        let root = self.folder(id)?;
        if !path.starts_with(root)
            || locations::sensitive(&path)
            || locations::inventory_only(&path)
            || checked_directory(&path)? != expected
            || plain_path(&path)? != path
        {
            return Err("Folder changed. Recheck before opening.".into());
        }
        Ok(path)
    }

    pub(super) fn storage_check(&self) -> Res<()> {
        locations::refresh();
        if locations::inventory_only(&self.home) {
            return Err("Synced catalog storage is inventory only".into());
        }
        if checked_directory(&self.home)? != self.home_id || plain_path(&self.home)? != self.home {
            return Err("Catalog storage changed".into());
        }
        for root in self.configured()? {
            if self.home.starts_with(&root.path) || root.path.starts_with(&self.home) {
                return Err("Catalog storage overlaps a configured root".into());
            }
        }
        Ok(())
    }
    pub(super) fn choices(&self, report: &ProjectPreview, mode: PreviewMode) -> Res<Vec<String>> {
        self.project_choices(report, mode, false, None)
            .map(|(paths, _)| paths)
    }

    /// The outer repository of a nested checkout must not track anything at
    /// or below it: those files would belong to two repositories.
    fn outer_tracks_nothing(&self, c: &Candidate, parent: &str) -> Res<()> {
        let outer = self.detail(parent)?.project.candidate;
        let rel = c
            .path
            .strip_prefix(&outer.path)
            .map_err(|_| "Nested checkout outside its parent")?
            .to_str()
            .ok_or("Unsupported nested path")?
            .replace('\\', "/");
        if rel.is_empty() || preview::git_dirs(&c.path)?.is_none() {
            return Err("Only independent Git checkouts are supported".into());
        }
        let listing = discovery::plumbing(&outer.path, &["ls-files", "--stage", "-z"], None)?;
        if !listing.status.success() || !listing.stderr.is_empty() {
            return Err("Could not read the outer repository's index".into());
        }
        let prefix = format!("{rel}/");
        let shared = listing.stdout.split(|b| *b == 0).any(|record| {
            // The outer repository's own registration of a submodule.
            if record.starts_with(b"160000 ") {
                return record
                    .splitn(2, |b| *b == b'\t')
                    .nth(1)
                    .is_some_and(|p| p.starts_with(prefix.as_bytes()));
            }
            record
                .splitn(2, |b| *b == b'\t')
                .nth(1)
                .is_some_and(|p| p == rel.as_bytes() || p.starts_with(prefix.as_bytes()))
        });
        if shared {
            return Err("The outer repository tracks files in this checkout".into());
        }
        Ok(())
    }

    /// `boundary` is the index listing from the live inspection that just
    /// produced `report` (see `live_preview`). With it, the boundary's own
    /// closing checks stand for the repeated catalog check and index reads;
    /// HEAD's tree is still read. Without it, everything is read again.
    fn project_choices(
        &self,
        report: &ProjectPreview,
        mode: PreviewMode,
        fresh_draft: bool,
        boundary: Option<&[u8]>,
    ) -> Res<(Vec<String>, BTreeSet<String>)> {
        let c = self.detail(&report.id)?.project.candidate;
        match (c.kind, &c.parent) {
            (DiscoveryKind::Bare, _) => {
                return Err("A bare repository has no working files to clean".into())
            }
            // A repository inside another one is cleaned on its own unless
            // the outer repository tracks files in it (a submodule's own
            // registration aside). Worktrees, submodules and plain folders
            // are cleaned like any checkout (PA-I72).
            (_, Some(parent)) => self.outer_tracks_nothing(&c, parent)?,
            (DiscoveryKind::Folder, None) if crate::evidence::inside_git(&c.path) => {
                return Err("Folder lies inside another Git repository".into())
            }
            _ => (),
        }
        locations::refresh();
        // The inspection behind `boundary` ended with this same check.
        if boundary.is_none() {
            self.live(&c)?;
        }
        if locations::inventory_only(&c.path) {
            return Err("Sync-managed folder is inventory only".into());
        }
        check_keep(&c.path)?;
        if c.path.components().next() != self.home.components().next() {
            return Err("Quarantine must be on the same local volume".into());
        }
        let mut eligible = if fresh_draft {
            policy::eligible_from_inspection(&c, report, mode, boundary)?
        } else {
            policy::eligible(&c, report, mode)?
        };
        for relative in &eligible {
            check_keep(
                c.path
                    .join(relative)
                    .parent()
                    .ok_or("Missing file parent")?,
            )?;
        }
        let tracked = tracked(&c.path, report.head.is_some(), boundary)?;
        eligible.retain(|path| !overlaps_tracked(&tracked, path));
        Ok((eligible, tracked))
    }

    pub fn cleanup_options(&self, ids: Vec<String>, mode: PreviewMode) -> Res<CleanupOptions> {
        self.cleanup_inspection(ids, mode, |_, _, _| {})
            .map(|(options, _)| options)
    }

    // Whole folders are a separate cleanup choice. Never let this widen
    // optional exclusions from ZIP archives or the file allowlist.
    fn directory_choice(
        &self,
        report: &ProjectPreview,
        relative: &str,
        allowed: &[String],
        tracked_paths: &BTreeSet<String>,
        draft: bool,
        cached: Option<&trees::Tree>,
    ) -> Res<trees::Tree> {
        let root = &report.path;
        let source = root.join(relative);
        let item = report
            .inspection
            .items
            .iter()
            .find(|i| {
                i.path == relative
                    && matches!(
                        i.group.as_str(),
                        "artifact" | "ignored_folder" | "environment"
                    )
                    && i.decision == "review"
            })
            .ok_or("Folder is protected")?;
        // Only share tracked paths resolved from this same live inspection.
        // Apply still rechecks local rules and opens each member directly.
        let check_tracked = || {
            let paths = tracked_paths;
            if overlaps_tracked(paths, relative) {
                return Err("Tracked files must stay in place".to_string());
            }
            Ok(())
        };
        if item.group == "environment" {
            // Recognized by its marker; deleted whole in Clean and Deep clean
            // without an ignore rule or a look inside. Tracked files and keep
            // markers still protect it.
            check_keep(&source)?;
            if self
                .configured()?
                .iter()
                .any(|r| r.path.starts_with(&source))
            {
                return Err("A configured location lies inside this environment".into());
            }
            check_tracked()?;
            let tree = match cached {
                Some(t) if identity(&source)? == t.id && Some(t.bytes) == item.bytes => t.clone(),
                // A build or dev server writing into the folder between the
                // size check and this walk changes its size, not what it is
                // (PA-I72). This walk is the evidence the deletion uses.
                _ => trees::inspect_environment(root, relative, draft)?,
            };
            return Ok(tree);
        }
        let scratch = item.group == "ignored_folder";
        // Avoid a fresh set of Git subprocesses for every unrelated ignored
        // directory. No independent file evidence means no possible choice.
        if scratch {
            let prefix = format!("{relative}/");
            if report
                .inspection
                .items
                .iter()
                .any(|i| i.path.starts_with(&prefix) && preview::database_member(&i.path))
            {
                return Err("Local database files and their logs must stay together. Other eligible files are listed separately.".into());
            }
            if !allowed.iter().any(|path| path.starts_with(&prefix)) {
                return Err("No verified scratch output in this folder".into());
            }
        }
        let rule = item
            .rule
            .as_deref()
            .filter(|r| scratch || r.starts_with(".gitignore:"))
            .ok_or("No local ignore rule for the entire folder")?;
        if !draft {
            preview::recheck_local_rule(root, relative, rule)?;
        }
        check_keep(&source)?;
        if (!scratch && !policy::tree_context(root, relative))
            || self
                .configured()?
                .iter()
                .any(|r| r.path.starts_with(&source))
            || locations::protected_for_cleanup(&source)
        {
            return Err("Shared, protected or unverified dependency location".into());
        }
        check_tracked()?;
        if scratch {
            return trees::inspect_scratch(root, relative, allowed);
        }
        // As for environments: this walk, not the earlier size, is the
        // evidence the deletion uses (PA-I72).
        trees::inspect(root, relative)
    }

    pub fn cleanup_inspection(
        &self,
        ids: Vec<String>,
        mode: PreviewMode,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<(CleanupOptions, PreviewPlan)> {
        if !cfg!(windows) {
            return Err("Quarantine requires Windows NTFS".into());
        }
        let _guard = self.action_lock()?;
        self.storage_check()?;
        let snapshot = self.preview_chunks(ids, mode, progress)?;
        let mut pending = self.empty_review(mode)?;
        for report in &snapshot.projects {
            // An explicit live review supersedes any previous saved result.
            self.dirty.invalidate(&report.path);
            self.append_project(&mut pending, report, &BTreeMap::new(), None)?;
        }
        self.publish(pending, snapshot)
    }

    fn empty_review(&self, mode: PreviewMode) -> Res<Pending> {
        let operation_id = nonce();
        let directory = self.home.join(format!("quarantine-{operation_id}"));
        Ok(Pending {
            plan: CleanupOptions {
                direct_confirmation: false,
                warnings: vec![],
                version: 1,
                operation_id,
                expires: now()? + DRAFT_SECONDS,
                mode,
                entries: vec![],
                exclusions: vec![],
            },
            files: BTreeMap::new(),
            tracked_folders: BTreeMap::new(),
            reports: BTreeMap::new(),
            phrase: None,
            deleting: false,
            absent: vec![],
            unavailable: vec![],
            directory,
        })
    }
    fn append_project(
        &self,
        pending: &mut Pending,
        report: &ProjectPreview,
        hints: &BTreeMap<String, trees::Tree>,
        boundary: Option<&[u8]>,
    ) -> Res<()> {
        let mode = pending.plan.mode;

        let label = report.path.display();
        if mode == PreviewMode::Artifacts {
            if let Some(folder) = tracked_parent(report) {
                pending.tracked_folders.insert(report.id.clone(), folder);
            }
        }
        let (mut eligible, draft_tracked) = match self.project_choices(report, mode, true, boundary)
        {
            Ok(paths) => paths,
            Err(e) => {
                if report.inspection.blockers.is_empty() {
                    pending.plan.warnings.push(format!("{label} · {e}"));
                }
                pending.plan.exclusions.push(format!("{label}: {e}"));
                return Ok(());
            }
        };
        for reason in &report.inspection.blockers {
            pending.plan.exclusions.push(format!("{label}: {reason}"))
        }
        let mut directories = BTreeMap::new();
        let mut groups = BTreeSet::new();
        for item in &report.inspection.items {
            if item.group == "ignored_folder"
                || item.group == "environment"
                || (item.group == "artifact"
                    && matches!(
                        item.path.as_str(),
                        "target" | "node_modules" | "venv" | ".venv"
                    ))
            {
                groups.insert(item.path.as_str());
                if item.decision != "review" {
                    // Say why a whole dependency or build folder stays.
                    if item.group == "environment" && item.decision == "blocked" {
                        pending.plan.warnings.push(format!(
                            "{label} / {} cannot be cleaned as a whole — {}",
                            item.path, item.reason
                        ));
                    }
                    continue;
                }
                let prefix = format!("{}/", item.path);
                let choice = self.directory_choice(
                    report,
                    &item.path,
                    &eligible,
                    &draft_tracked,
                    true,
                    hints.get(&item.path),
                );
                // A mixed target may still have independently proven Cargo
                // metadata. In a mixed ignored folder, Deep clean still
                // offers each ignored file that qualifies on its own.
                if (item.path != "target" && item.group != "ignored_folder") || choice.is_ok() {
                    eligible.retain(|p| !p.starts_with(&prefix));
                }
                match choice {
                    Ok(tree) => {
                        directories.insert(item.path.clone(), tree);
                        eligible.push(item.path.clone());
                    }
                    Err(reason) => {
                        let message = format!(
                            "{label} / {} cannot be cleaned as a whole — {reason}",
                            item.path
                        );
                        pending.plan.warnings.push(message.clone());
                        pending.plan.exclusions.push(message);
                    }
                }
            }
        }
        for item in &report.inspection.items {
            if eligible.contains(&item.path)
                || (item.decision == "review" && groups.contains(item.path.as_str()))
            {
                continue;
            }
            if !item
                .path
                .match_indices('/')
                .any(|(i, _)| groups.contains(&item.path[..i]))
            {
                pending
                    .plan
                    .exclusions
                    .push(format!("{label} / {} — {}", item.path, item.reason));
            }
        }
        for relative in eligible {
            let (stamp, bytes, directory) = if let Some(tree) = directories.remove(&relative) {
                let bytes = tree.bytes;
                (Evidence::Directory(tree), bytes, true)
            } else {
                match quarantine::stamp(&report.path, &relative) {
                    Ok(s) => {
                        let bytes = s.bytes;
                        (Evidence::File(s), bytes, false)
                    }
                    Err(e) => {
                        pending
                            .plan
                            .warnings
                            .push(format!("{label} / {relative} · {e}"));
                        pending
                            .plan
                            .exclusions
                            .push(format!("{label} / {relative}: {e}"));
                        continue;
                    }
                }
            };
            let item = report
                .inspection
                .items
                .iter()
                .find(|i| i.path == relative && i.decision == "review")
                .ok_or("Missing inspection evidence")?;
            let id = nonce();
            let source = report.path.join(&relative);
            let reason = format!(
                "{} · {}",
                item.group,
                item.rule
                    .as_deref()
                    .unwrap_or("Verified local artifact context")
            );
            pending.plan.entries.push(CleanupEntry {
                object_id: identity(&source)?,
                revision_hint: revision_hint(&stamp),
                recommended: matches!(item.group.as_str(), "artifact" | "environment"),
                directory,
                head: report.head.clone().unwrap_or_default(),
                index_stamp: report
                    .index_stamp
                    .clone()
                    .ok_or("Missing index fingerprint")?,
                id: id.clone(),
                checkout_id: report.id.clone(),
                source,
                destination: pending.directory.join(format!("{id}.quarantined")),
                bytes,
                reason: if directory {
                    format!("Entire local folder · {reason}")
                } else {
                    reason
                },
                recycle: false,
            });
            pending.files.insert(id, Choice { relative, stamp });
        }
        pending.reports.insert(report.id.clone(), report.clone());
        Ok(())
    }

    fn publish(
        &self,
        mut pending: Pending,
        snapshot: PreviewPlan,
    ) -> Res<(CleanupOptions, PreviewPlan)> {
        let mode = pending.plan.mode;
        expiration(&pending.plan)?;
        // Only what can be selected decides how it is confirmed. Warnings,
        // exclusions and blocked projects are never part of the plan.
        pending.plan.direct_confirmation = mode == PreviewMode::Artifacts
            && !pending.plan.entries.is_empty()
            && pending.plan.entries.iter().all(|e| e.recommended);
        // Show the outcome of confirm_cleanup without binding the pending
        // draft to deletion. A separate quarantine action can use it too.
        let mut result = pending.plan.clone();
        for entry in &mut result.entries {
            entry.recycle = mode == PreviewMode::Squeaky && !entry.recommended;
        }
        let mut active = self.actions.0.lock().map_err(|_| "Review unavailable")?;
        let mut standby = self.actions.1.lock().map_err(|_| "Review unavailable")?;
        let previous = active.replace(pending);
        // Keep the other scope's untouched draft for the same projects.
        *standby = previous.filter(|old| {
            let same = |p: &Pending| p.reports.keys().cloned().collect::<BTreeSet<_>>();
            let new = active.as_ref().expect("just stored");
            old.plan.mode != new.plan.mode && old.phrase.is_none() && same(old) == same(new)
        });
        Ok((result, snapshot))
    }

    /// Preflight before any removal. Git state, blockers and each selected
    /// item's eligibility are checked live. Files and ignored folders must
    /// match the review exactly. A recognized generated folder (a unit) must
    /// still be the same folder and still qualify, but its contents may have
    /// changed: tools rewrite them all the time, and the whole folder is
    /// removed anyway. Its fresh member inventory replaces the reviewed one,
    /// so removal compares against what was just checked (PA-I71).
    fn recheck(&self, p: &mut Pending) -> Res<()> {
        expiration(&p.plan)?;
        self.storage_check()?;
        let ids = p
            .plan
            .entries
            .iter()
            .map(|e| e.checkout_id.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let refreshed = Mutex::new(Vec::<(String, trees::Tree)>::new());
        let reports = Mutex::new(Vec::<ProjectPreview>::new());
        {
            let p = &*p;
            for batch in ids.chunks(REVIEW_WORKERS) {
                inspect_batch(batch, |id| {
                    let (report, boundary) = self.live_preview(id, p.plan.mode)?;
                    let expected = p.reports.get(&report.id).ok_or("Unexpected checkout")?;
                    if report.id != expected.id
                        || report.path != expected.path
                        || report.head != expected.head
                        || report.index_stamp != expected.index_stamp
                        || report.inspection.blockers != expected.inspection.blockers
                    {
                        return Err("Checkout evidence changed. No cleanup performed.".into());
                    }
                    let (paths, tracked) =
                        self.project_choices(&report, p.plan.mode, true, boundary.as_deref())?;
                    for entry in p.plan.entries.iter().filter(|e| e.checkout_id == report.id) {
                        let file = &p.files[&entry.id];
                        let valid = match &file.stamp {
                            Evidence::Directory(tree) => {
                                let live = self.directory_choice(
                                    &report,
                                    &file.relative,
                                    &paths,
                                    &tracked,
                                    false,
                                    None,
                                )?;
                                if live == *tree {
                                    true
                                } else if tree.is_unit() && live.is_unit() && live.id == tree.id {
                                    refreshed
                                        .lock()
                                        .map_err(|_| "Review unavailable")?
                                        .push((entry.id.clone(), live));
                                    true
                                } else {
                                    false
                                }
                            }
                            Evidence::File(stamp) => {
                                paths.contains(&file.relative)
                                    && quarantine::stamp(&report.path, &file.relative)? == *stamp
                            }
                        };
                        if !valid {
                            return Err("File or ownership changed. No cleanup performed.".into());
                        }
                    }
                    reports
                        .lock()
                        .map_err(|_| "Review unavailable")?
                        .push(report);
                    Ok(())
                })?;
            }
        }
        for (id, tree) in refreshed.into_inner().map_err(|_| "Review unavailable")? {
            if let Some(choice) = p.files.get_mut(&id) {
                choice.stamp = Evidence::Directory(tree);
            }
        }
        // The run compares each item against this preflight, strictly.
        for report in reports.into_inner().map_err(|_| "Review unavailable")? {
            p.reports.insert(report.id.clone(), report);
        }
        expiration(&p.plan)
    }

    fn select_cleanup(
        slot: &mut Option<Pending>,
        operation_id: &str,
        selected: &[String],
        direct: bool,
    ) -> Res<Pending> {
        let p = slot
            .as_mut()
            .filter(|p| p.plan.operation_id == operation_id && p.phrase.is_none())
            .ok_or("No current draft")?;
        if direct && !p.plan.direct_confirmation {
            return Err("Separate confirmation required for this review".into());
        }
        let unique: HashSet<_> = selected.iter().collect();
        if selected.is_empty()
            || selected.len() > MAX_FILES
            || unique.len() != selected.len()
            || selected.iter().any(|id| !p.files.contains_key(id))
        {
            return Err(format!(
                "Select 1–{MAX_FILES} distinct items from this draft"
            ));
        }
        for entry in &p.plan.entries {
            if !unique.contains(&entry.id) {
                p.plan
                    .exclusions
                    .push(format!("Unselected: {}", entry.source.display()));
            }
        }
        p.plan.entries.retain(|e| unique.contains(&e.id));
        p.plan.direct_confirmation = false;
        slot.take().ok_or("Expired draft".into())
    }

    /// The desktop's explicit confirmation is bound to the immutable draft.
    /// Never accept a renderer-supplied classification, source or destination.
    pub fn confirm_artifacts(
        &self,
        operation_id: String,
        selected: Vec<String>,
        confirmed: bool,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        if !confirmed {
            return Err("Confirm quarantine first".into());
        }
        let _guard = self.action_lock()?;
        let pending = {
            let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
            Self::select_cleanup(&mut slot, &operation_id, &selected, true)?
        };
        self.execute_cleanup(pending, progress)
    }

    /// The one confirmation for Clean and Deep clean. Nothing is typed.
    /// `risky` must name exactly the selected entries that are not verified
    /// build output, so they are always confirmed as an explicit batch.
    /// Clean deletes verified output permanently. Deep clean moves the
    /// selected ignored files to quarantine.
    pub fn confirm_cleanup(
        &self,
        operation_id: String,
        selected: Vec<String>,
        risky: Vec<String>,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        let accepted = self.accept_cleanup(operation_id, selected, risky)?;
        self.run_cleanup(accepted, progress)
    }

    /// The first half of `confirm_cleanup`: bind the accepted items to a
    /// live check and take the review out of the dialog's slot, so another
    /// review can open at once while this one waits in the queue (R6.36).
    /// Nothing is deleted.
    pub fn accept_cleanup(
        &self,
        operation_id: String,
        selected: Vec<String>,
        risky: Vec<String>,
    ) -> Res<AcceptedCleanup> {
        self.activate(&operation_id)?;
        let absent = {
            let slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
            let p = slot
                .as_ref()
                .filter(|p| p.plan.operation_id == operation_id && p.phrase.is_none())
                .ok_or("No current draft")?;
            absent::split(self, p, &selected, &risky)?
        };
        let mut selected = selected;
        selected.retain(|id| !absent.iter().any(|entry| entry.id == *id));
        if selected.is_empty() {
            let _guard = self.action_lock()?;
            self.storage_check()?;
            let mut p = {
                let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
                if !slot
                    .as_ref()
                    .is_some_and(|p| p.plan.operation_id == operation_id && p.phrase.is_none())
                {
                    return Err("No current draft".into());
                }
                slot.take().ok_or("No current draft")?
            };
            p.plan.entries.clear();
            p.plan.expires = now()? + DRAFT_SECONDS;
            p.directory = self.home.join(format!("cleanup-{}", p.plan.operation_id));
            p.deleting = true;
            p.absent = absent;
            return Ok(AcceptedCleanup(p));
        }
        let _ = risky;
        let (operation_id, selected, risky, unavailable, original) = self
            .measured_stage("cleanup.refresh", || {
                self.refresh_draft(operation_id, selected, !absent.is_empty())
            })?;
        if selected.is_empty() {
            // Nothing accepted is still offered: report each item.
            let _guard = self.action_lock()?;
            self.storage_check()?;
            let mut p = {
                let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
                slot.take().ok_or("No current draft")?
            };
            p.plan.operation_id = operation_id;
            p.plan.entries.clear();
            p.plan.expires = now()? + DRAFT_SECONDS;
            p.directory = self.home.join(format!("cleanup-{}", p.plan.operation_id));
            p.deleting = true;
            p.absent = absent;
            p.unavailable = unavailable;
            return Ok(AcceptedCleanup(p));
        }
        let _guard = self.action_lock()?;
        let mut pending = {
            let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
            let p = slot
                .as_ref()
                .filter(|p| p.plan.operation_id == operation_id && p.phrase.is_none())
                .ok_or("No current draft")?;
            let chosen: HashSet<&String> = selected.iter().collect();
            let named: HashSet<&String> = risky.iter().collect();
            let expected: HashSet<&String> = p
                .plan
                .entries
                .iter()
                .filter(|e| !e.recommended && chosen.contains(&e.id))
                .map(|e| &e.id)
                .collect();
            if named.len() != risky.len() || named != expected {
                return Err("Confirm the items the app couldn't verify".into());
            }
            let artifacts = p.plan.mode == PreviewMode::Artifacts;
            Self::select_cleanup(&mut slot, &operation_id, &selected, artifacts)?
        };
        self.bind_deletion(&mut pending, true)?;
        // Restore the IDs the desktop uses to match the receipt to its list.
        if !original.is_empty() {
            let mut fresh = std::mem::take(&mut pending.files);
            for entry in &mut pending.plan.entries {
                let choice = fresh.remove(&entry.id).ok_or(CHANGED)?;
                entry.id = original.get(&entry.id).ok_or(CHANGED)?.clone();
                pending.files.insert(entry.id.clone(), choice);
            }
        }
        pending.absent = absent;
        pending.unavailable = unavailable;
        Ok(AcceptedCleanup(pending))
    }

    /// The second half: delete what was accepted. Runs while other reviews
    /// open and close; runs never overlap, across processes too.
    pub fn run_cleanup(
        &self,
        accepted: AcceptedCleanup,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        self.execute_cleanup(accepted.0, progress)
    }

    /// Test seam: age the current draft past its window, as if the dialog
    /// had been left open. Never reachable from the desktop.
    #[doc(hidden)]
    pub fn expire_cleanup_review(&self) {
        if let Ok(mut slot) = self.actions.0.lock() {
            if let Some(p) = slot.as_mut() {
                p.plan.expires = 0;
            }
        }
    }

    /// Rebuild an expired draft for the selected projects. Selections carry
    /// over by checkout, path and evidence; any difference is reported as a
    /// change and nothing is touched.
    /// Rust tests only: recycle into `folder`, or refuse every item when
    /// `folder` is `None`. Never used by the desktop.
    #[doc(hidden)]
    pub fn simulate_recycle_bin(&self, folder: Option<PathBuf>) {
        if let Ok(mut bin) = self.actions.2.lock() {
            *bin = Some(folder.map_or(SimulatedBin::Refuse, SimulatedBin::Folder));
        }
    }

    pub(super) fn send_to_bin(&self, source: &Path) -> Res<recycle::Outcome> {
        let simulated = self
            .actions
            .2
            .lock()
            .map_err(|_| "Review unavailable")?
            .clone();
        match simulated {
            None => recycle::recycle(source),
            Some(SimulatedBin::Refuse) => {
                Err("The Recycle Bin can't take this item. Nothing was removed.".into())
            }
            Some(SimulatedBin::Folder(bin)) => {
                let name = source.file_name().ok_or("Missing name")?;
                let target = bin.join(format!(
                    "{}-{}",
                    Uuid::new_v4().simple(),
                    name.to_string_lossy()
                ));
                fs::rename(source, target).map_err(err)?;
                Ok(recycle::Outcome::Recycled)
            }
        }
    }

    /// Make the standby draft active when the desktop confirms the other
    /// scope. The draft is unchanged; it is still refreshed and revalidated.
    fn activate(&self, operation_id: &str) -> Res<()> {
        let mut active = self.actions.0.lock().map_err(|_| "Review unavailable")?;
        let mut standby = self.actions.1.lock().map_err(|_| "Review unavailable")?;
        if standby
            .as_ref()
            .is_some_and(|p| p.plan.operation_id == operation_id)
        {
            std::mem::swap(&mut *active, &mut *standby);
        }
        Ok(())
    }

    /// Bind the accepted items to one live check of their projects. An
    /// item is matched by project and path; a recognized folder by what it
    /// is, not its size or contents (PA-I71). An accepted item the live
    /// check no longer offers is returned with the reason, so it is reported
    /// on its own while the others go ahead (PA-I72).
    #[allow(clippy::type_complexity)]
    fn refresh_draft(
        &self,
        operation_id: String,
        selected: Vec<String>,
        force: bool,
    ) -> Res<(
        String,
        Vec<String>,
        Vec<String>,
        Vec<(CleanupEntry, String)>,
        HashMap<String, String>,
    )> {
        fn key(e: &CleanupEntry) -> (CheckoutId, PathBuf, bool) {
            (e.checkout_id.clone(), e.source.clone(), e.directory)
        }
        let (ids, mode, chosen) = {
            let slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
            let p = slot
                .as_ref()
                .filter(|p| p.plan.operation_id == operation_id && p.phrase.is_none())
                .ok_or("No current draft")?;
            let chosen: Vec<CleanupEntry> = p
                .plan
                .entries
                .iter()
                .filter(|e| selected.contains(&e.id))
                .cloned()
                .collect();
            if !force && now()? < p.plan.expires && p.files.len() == p.plan.entries.len() {
                let risky = chosen
                    .iter()
                    .filter(|e| !e.recommended)
                    .map(|e| e.id.clone())
                    .collect();
                return Ok((operation_id, selected, risky, vec![], HashMap::new()));
            }
            let ids = chosen
                .iter()
                .map(|e| e.checkout_id.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            (ids, p.plan.mode, chosen)
        };
        if ids.is_empty() {
            return Err(format!(
                "Select 1–{MAX_FILES} distinct items from this draft"
            ));
        }
        let fresh = self.cleanup_options(ids, mode)?;
        let by_key: HashMap<_, _> = fresh.entries.iter().map(|e| (key(e), e)).collect();
        let (mut ids, mut risky, mut unavailable) = (vec![], vec![], vec![]);
        let mut original = HashMap::new();
        for old in chosen {
            match by_key.get(&key(&old)) {
                Some(live) => {
                    ids.push(live.id.clone());
                    original.insert(live.id.clone(), old.id.clone());
                    if !live.recommended {
                        risky.push(live.id.clone());
                    }
                }
                None => {
                    let shown = old.source.display().to_string();
                    let reason = fresh
                        .warnings
                        .iter()
                        .chain(&fresh.exclusions)
                        .find(|w| w.contains(&shown) || w.replace('/', "\\").contains(&shown))
                        .map(|w| w.rsplit(['—', '·']).next().unwrap_or(w).trim().to_owned())
                        .unwrap_or_else(|| {
                            "No longer offered by a fresh check of the project".into()
                        });
                    unavailable.push((old, reason));
                }
            }
        }
        Ok((fresh.operation_id, ids, risky, unavailable, original))
    }

    pub fn review_cleanup(
        &self,
        operation_id: String,
        selected: Vec<String>,
    ) -> Res<CleanupReview> {
        self.prepare_selection(operation_id, selected, false)
    }

    pub fn review_deletion(
        &self,
        operation_id: String,
        selected: Vec<String>,
    ) -> Res<CleanupReview> {
        self.prepare_selection(operation_id, selected, true)
    }

    fn prepare_selection(
        &self,
        operation_id: String,
        selected: Vec<String>,
        deleting: bool,
    ) -> Res<CleanupReview> {
        let _guard = self.action_lock()?;
        let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
        let mut pending = Self::select_cleanup(&mut slot, &operation_id, &selected, false)?;
        let p = &mut pending;
        if deleting {
            self.bind_deletion(p, false)?;
        }
        self.recheck(p)?;
        let mode = match p.plan.mode {
            PreviewMode::Artifacts => "ARTIFACTS",
            PreviewMode::Squeaky => "SQUEAKY",
        };
        let phrase = if p.plan.mode == PreviewMode::Artifacts {
            nonce()[..8].to_owned()
        } else {
            format!("QUARANTINE {mode} {} {}", selected.len(), &nonce()[..8])
        };
        p.phrase = Some(phrase.clone());
        let review = CleanupReview {
            plan: p.plan.clone(),
            phrase,
        };
        *slot = Some(pending);
        Ok(review)
    }

    fn bind_deletion(&self, p: &mut Pending, allow_deep: bool) -> Res<()> {
        // Clean deletes verified build output. Deep clean (owner decision,
        // 2026-12-19) also deletes what the project's .gitignore matches,
        // only through confirm_cleanup.
        let deep = allow_deep && p.plan.mode == PreviewMode::Squeaky;
        if (p.plan.mode != PreviewMode::Artifacts && !deep)
            || p.plan.entries.is_empty()
            || p.plan.entries.iter().any(|e| {
                (!e.recommended && !deep)
                    || e.source == p.reports[&e.checkout_id].path
                    || !e.source.starts_with(&p.reports[&e.checkout_id].path)
            })
        {
            return Err("Only verified generated build output can be deleted".into());
        }
        p.deleting = true;
        p.directory = self.home.join(format!("cleanup-{}", p.plan.operation_id));
        for entry in &mut p.plan.entries {
            entry.destination.clear();
            // PA-8.4: what only .gitignore names goes to the Recycle Bin.
            // Verified build output is still deleted.
            entry.recycle = deep && !entry.recommended;
        }
        Ok(())
    }

    pub fn delete_artifacts(
        &self,
        operation_id: String,
        selected: Vec<String>,
        confirmed: bool,
        confirmation: Option<String>,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        if !confirmed {
            return Err("Confirm permanent deletion first".into());
        }
        let _guard = self.action_lock()?;
        let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
        let pending = if let Some(phrase) = confirmation {
            if !slot.as_ref().is_some_and(|p| {
                p.deleting
                    && p.plan.operation_id == operation_id
                    && p.phrase.as_ref() == Some(&phrase)
                    && selected.is_empty()
            }) {
                return Err("No matching deletion review".into());
            }
            slot.take().ok_or("Review already consumed")?
        } else {
            let mut pending = Self::select_cleanup(&mut slot, &operation_id, &selected, true)?;
            self.bind_deletion(&mut pending, false)?;
            pending
        };
        drop(slot);
        self.execute_cleanup(pending, progress)
    }

    pub fn apply_cleanup(
        &self,
        operation_id: String,
        confirmation: String,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        let _guard = self.action_lock()?;
        let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
        if !slot.as_ref().is_some_and(|p| {
            !p.deleting
                && p.plan.operation_id == operation_id
                && p.phrase.as_ref() == Some(&confirmation)
        }) {
            return Err("No matching confirmed review".into());
        }
        let p = slot.take().ok_or("Review already consumed")?;
        drop(slot);
        self.execute_cleanup(p, progress)
    }

    fn execute_cleanup(
        &self,
        p: Pending,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        let _run = self.run_lock()?;
        let mut ids: Vec<String> = p.reports.keys().cloned().collect();
        for entry in &p.absent {
            if !p.reports.contains_key(&entry.checkout_id) {
                if let Ok(root) = self.folder(&entry.checkout_id) {
                    self.dirty.invalidate(&root);
                }
                ids.push(entry.checkout_id.clone());
            }
        }
        for report in p.reports.values() {
            self.dirty.invalidate(&report.path);
        }
        let result =
            self.measured_stage("cleanup.apply", || self.execute_cleanup_inner(p, progress));
        // PA-I66: lower the saved estimates from the receipt once and leave
        // measuring to the next scheduled or explicit pass. Every project
        // that was reviewed or touched is pending, including on failure.
        if let Ok(receipt) = &result {
            let _ = self.apply_receipt(receipt);
        }
        let _ = self.mark_pending(&ids, "cleanup");
        result
    }
    fn execute_cleanup_inner(
        &self,
        mut p: Pending,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        // No project-wide recheck here (PA-I72): the accepted items were just
        // bound to a live check, and each is verified on its own below.
        expiration(&p.plan)?;
        self.storage_check()?;
        let mut results = p
            .absent
            .drain(..)
            .map(|entry| absent::receipt(self, entry))
            .collect::<Res<Vec<_>>>()?;
        for (mut entry, reason) in p.unavailable.drain(..) {
            entry.destination.clear();
            results.push(ReceiptItem {
                entry,
                status: "blocked".into(),
                message: reason,
                deleted_bytes: 0,
                reclaimed_bytes: 0,
            });
        }
        // Every selected item was just revalidated, and each is revalidated
        // again before it is touched. Give the run itself room to finish.
        p.plan.expires = now()? + APPLY_SECONDS;
        // Pin every selected file before the first move. A file that cannot
        // be pinned (parent change, stream, lock, identity drift) is reported
        // on its own; its project is left alone and the others continue.
        let mut preflight: HashMap<String, String> = HashMap::new();
        let mut pins = Vec::new();
        for e in &p.plan.entries {
            let choice = &p.files[&e.id];
            let Evidence::File(stamp) = &choice.stamp else {
                continue;
            };
            match quarantine::pin(&p.reports[&e.checkout_id].path, &choice.relative, stamp) {
                Ok(pin) => pins.push(pin),
                Err(reason) => {
                    preflight.insert(e.id.clone(), reason);
                }
            }
        }
        // Reopen against the captured stamp after the final inspection. An
        // exclusive preflight handle would make inspection report a locked file.
        drop(pins);
        expiration(&p.plan)?;
        let _home = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        fs::create_dir(&p.directory).map_err(err)?;
        let _directory = quarantine::lock_directory(&p.directory)?;
        checked_directory(&p.directory)?;
        let receipt_path = p.directory.join("receipt.jsonl");
        let mut opts = File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
        }
        let mut ledger = opts
            .create_new(true)
            .write(true)
            .open(&receipt_path)
            .map_err(err)?;
        append(&mut ledger, &p.plan)?;
        for row in &results {
            append(&mut ledger, row)?;
        }
        let mut remaining = p.reports.clone();
        let mut outcomes: HashMap<String, recycle::Outcome> = HashMap::new();
        // One live look per project per run (PA-I72). Each item is then
        // checked on its own evidence; activity elsewhere in the project
        // (an agent writing notes, a build, an editor's `git status`) no
        // longer fails the run.
        let mut live_views: HashMap<CheckoutId, (ProjectPreview, Vec<String>, BTreeSet<String>)> =
            HashMap::new();
        for (index, entry) in p.plan.entries.iter().enumerate() {
            progress(index + 1, p.plan.entries.len(), &entry.checkout_id);
            let report = &p.reports[&entry.checkout_id];
            let mut removed = trees::Removed::default();
            let result = if let Some(reason) = preflight.get(&entry.id) {
                Err(reason.clone())
            } else {
                (|| {
                    expiration(&p.plan)?;
                    let file = &p.files[&entry.id];
                    if !live_views.contains_key(&entry.checkout_id) {
                        // The review's own live check; only the eligibility
                        // list is read again (Git index and HEAD).
                        let live = report.clone();
                        let (allowed, tracked) =
                            self.project_choices(&live, p.plan.mode, true, None)?;
                        live_views.insert(entry.checkout_id.clone(), (live, allowed, tracked));
                    }
                    let (live, allowed, tracked) = &live_views[&entry.checkout_id];
                    let item = report
                        .inspection
                        .items
                        .iter()
                        .find(|i| i.path == file.relative && i.decision == "review")
                        .ok_or("Reviewed evidence missing")?;
                    let fresh_tree;
                    let (pin, dir_tree) = match &file.stamp {
                        // The file itself must be exactly as reviewed: a
                        // changed ignored file may be new work.
                        Evidence::File(stamp) if allowed.contains(&file.relative) => (
                            Some(quarantine::pin(&report.path, &file.relative, stamp)?),
                            None,
                        ),
                        Evidence::Directory(tree) => {
                            fresh_tree = self
                                .directory_choice(
                                    live,
                                    &file.relative,
                                    allowed,
                                    tracked,
                                    false,
                                    None,
                                )
                                .map_err(|e| format!("No longer offered: {e}"))?;
                            // A generated folder may be rewritten by its tool
                            // at any time; it is the same folder and still
                            // qualifies, so it goes as it is now (PA-I71/72).
                            // An ignored folder of other files must hold only
                            // what was reviewed.
                            let generated =
                                matches!(item.group.as_str(), "environment" | "artifact");
                            if (generated && fresh_tree.id != tree.id)
                                || (!generated && fresh_tree != *tree)
                            {
                                return Err(
                                    "Files were added to this folder after the review".into()
                                );
                            }
                            (None, Some(&fresh_tree))
                        }
                        _ => return Err("This file is no longer offered for cleanup".into()),
                    };
                    match (item.group.as_str(), p.plan.mode) {
                        ("artifact" | "environment", _) => (),
                        ("ignored" | "ignored_folder", PreviewMode::Squeaky) => {
                            preview::recheck_local_rule(
                                &report.path,
                                &file.relative,
                                item.rule.as_deref().ok_or("Missing reviewed ignore rule")?,
                            )?
                        }
                        _ => return Err("File outside the confirmed cleanup mode".into()),
                    }
                    // The real risk from Git is only that this item became
                    // tracked; commits and staging elsewhere do not matter.
                    let check = || {
                        // A folder without Git tracks nothing (PA-I72).
                        let listing = if preview::git_dirs(&report.path)?.is_none() {
                            vec![]
                        } else {
                            let out = discovery::plumbing(
                                &report.path,
                                &["ls-files", "--stage", "-z"],
                                None,
                            )?;
                            if !out.status.success() {
                                return Err("Could not read the Git index".into());
                            }
                            out.stdout
                        };
                        let rel = file.relative.as_bytes();
                        let now_tracked = listing.split(|b| *b == 0).any(|record| {
                            record.splitn(2, |b| *b == b'\t').nth(1).is_some_and(|p| {
                                p == rel
                                    || (p.len() > rel.len()
                                        && p.starts_with(rel)
                                        && p[rel.len()] == b'/')
                            })
                        });
                        if now_tracked {
                            return Err("Git now tracks this item".into());
                        }
                        locations::refresh();
                        if locations::protected_for_cleanup(&entry.source) {
                            return Err("Protected location".into());
                        }
                        check_keep(entry.source.parent().ok_or("Missing file parent")?)?;
                        expiration(&p.plan)
                    };
                    match (dir_tree, pin) {
                        (None, Some(pin)) => {
                            check()?;
                            if entry.recycle {
                                // The shell needs the file closed; the pin
                                // has just proven it unchanged.
                                drop(pin);
                                let outcome = self.send_to_bin(&entry.source)?;
                                removed.logical = entry.bytes;
                                removed.members = 1;
                                outcomes.insert(entry.id.clone(), outcome);
                            } else if entry.destination.as_os_str().is_empty() {
                                removed.allocated = pin.delete()?;
                                removed.logical = entry.bytes;
                                removed.members = 1;
                            } else {
                                pin.quarantine(&entry.destination)?;
                            }
                        }
                        (Some(tree), None) if entry.recycle => {
                            trees::final_check(&report.path, &file.relative, tree, &|| {
                                if item.group != "environment" || item.rule.is_some() {
                                    preview::recheck_local_rule(
                                        &report.path,
                                        &file.relative,
                                        item.rule.as_deref().ok_or("Missing repository rule")?,
                                    )?;
                                }
                                check()
                            })?;
                            let outcome = self.send_to_bin(&entry.source)?;
                            removed.logical = entry.bytes;
                            removed.members = 1;
                            outcomes.insert(entry.id.clone(), outcome);
                        }
                        (Some(tree), None) if entry.destination.as_os_str().is_empty() => {
                            let revalidate = || {
                                if item.group == "artifact"
                                    && !policy::tree_context(&report.path, &file.relative)
                                {
                                    return Err("Project configuration changed".into());
                                }
                                if item.group != "environment" || item.rule.is_some() {
                                    preview::recheck_local_rule(
                                        &report.path,
                                        &file.relative,
                                        item.rule.as_deref().ok_or("Missing repository rule")?,
                                    )?;
                                }
                                check()
                            };
                            trees::delete_output(
                                &report.path,
                                &file.relative,
                                tree,
                                &revalidate,
                                &mut removed,
                            )?;
                        }
                        (Some(tree), None) => {
                            quarantine::move_checkout(
                                &entry.source,
                                &entry.destination,
                                &tree.id,
                                &|| {
                                    check()?;
                                    trees::final_check(
                                        &report.path,
                                        &file.relative,
                                        tree,
                                        &|| {
                                            if item.group == "artifact"
                                                && !policy::tree_context(
                                                    &report.path,
                                                    &file.relative,
                                                )
                                            {
                                                return Err("Project configuration changed".into());
                                            }
                                            if item.group != "environment" || item.rule.is_some() {
                                                preview::recheck_local_rule(
                                                    &report.path,
                                                    &file.relative,
                                                    item.rule
                                                        .as_deref()
                                                        .ok_or("Missing repository rule")?,
                                                )?;
                                            }
                                            check()
                                        },
                                    )?;
                                    expiration(&p.plan)
                                },
                            )?;
                        }
                        _ => return Err("Inconsistent review".into()),
                    }
                    // Only account for the exact completed move. Never rediscover
                    // and adopt new work as part of an already reviewed selection.
                    if let Some(report) = remaining.get_mut(&entry.checkout_id) {
                        let prefix = format!("{}/", file.relative);
                        report.inspection.items.retain(|item| {
                            item.path != file.relative
                                && !(entry.directory && item.path.starts_with(&prefix))
                        });
                        for item in &mut report.inspection.items {
                            if item.group == "artifact"
                                && file.relative.starts_with(&format!("{}/", item.path))
                            {
                                item.bytes = item.bytes.and_then(|n| n.checked_sub(entry.bytes));
                            }
                        }
                    }
                    Ok(())
                })()
            };
            // Items are independent and each is revalidated on its own. A
            // failure stops only that item (PA-I72).
            let (status, message) = match result {
                Ok(()) if entry.recycle => match outcomes.get(&entry.id) {
                    Some(recycle::Outcome::Recycled) => {
                        ("recycled", "Moved to the Recycle Bin".into())
                    }
                    _ => (
                        "deleted",
                        "Windows deleted this permanently instead of recycling it".into(),
                    ),
                },
                Ok(()) if entry.destination.as_os_str().is_empty() => {
                    ("deleted", "Permanently deleted".into())
                }
                Ok(()) => ("quarantined", "Moved without replacement".into()),
                Err(reason) => {
                    let status = if removed.members > 0 {
                        "partial"
                    } else {
                        "blocked"
                    };
                    (status, reason)
                }
            };
            let row = ReceiptItem {
                deleted_bytes: removed.logical,
                reclaimed_bytes: removed.allocated,
                entry: entry.clone(),
                status: status.into(),
                message,
            };
            append(&mut ledger, &row).map_err(|_| {
                format!(
                    "Receipt interrupted. Check the source and operation log at {}",
                    p.directory.display()
                )
            })?;
            results.push(row);
        }
        let receipt = ActionReceipt {
            permanent: p.deleting,
            version: p.plan.version,
            operation_id: p.plan.operation_id,
            mode: p.plan.mode,
            finished: now()?,
            receipt_path,
            items: results,
            exclusions: p.plan.exclusions,
        };
        append(&mut ledger, &receipt).map_err(|_| {
            format!(
                "Receipt summary incomplete. See {}",
                receipt.receipt_path.display()
            )
        })?;
        Ok(receipt)
    }
}

fn append(ledger: &mut File, value: &impl serde::Serialize) -> Res<()> {
    serde_json::to_writer(&mut *ledger, value).map_err(err)?;
    ledger.write_all(b"\n").map_err(err)?;
    ledger.sync_all().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiry_includes_the_deadline() {
        let plan = CleanupOptions {
            direct_confirmation: false,
            warnings: vec![],
            version: 1,
            operation_id: nonce(),
            mode: PreviewMode::Squeaky,
            expires: now().unwrap(),
            entries: vec![],
            exclusions: vec![],
        };
        assert_eq!(expiration(&plan).unwrap_err(), "Review expired");
    }

    #[cfg(windows)]
    #[test]
    fn pinned_file_requires_the_same_local_rule() {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let root = temp.path();
        let mut git = std::process::Command::new("git");
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                git.env_remove(key);
            }
        }
        assert!(git
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", root.join("empty"))
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success());
        let path = "scratch.tmp";
        let rule = ".gitignore:1: *.tmp";
        fs::write(root.join(path), "scratch").unwrap();
        fs::write(root.join(".gitignore"), "*.tmp\n").unwrap();
        let stamp = quarantine::stamp(root, path).unwrap();
        let _pin = quarantine::pin(root, path, &stamp).unwrap();
        preview::recheck_local_rule(root, path, rule).unwrap();
        for altered in [
            "# new line\n*.tmp\n",
            "scratch.tmp\n",
            "*.tmp\n!scratch.tmp\n",
            "",
        ] {
            fs::write(root.join(".gitignore"), altered).unwrap();
            assert!(preview::recheck_local_rule(root, path, rule).is_err());
        }
        fs::write(root.join(".git/info/exclude"), "*.tmp\n").unwrap();
        assert!(preview::recheck_local_rule(root, path, rule).is_err());
    }
}
