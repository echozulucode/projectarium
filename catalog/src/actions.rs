//! Backend-only, one-shot plans. No path, receipt or inspection is accepted as input.
use super::*;
use crate::{
    evidence::{now, revision},
    quarantine::{self, Stamp},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Mutex,
};
use uuid::Uuid;

const MAX_FILES: usize = 128;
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
pub(super) struct Session(Mutex<Option<Pending>>);

struct Pending {
    plan: CleanupOptions,
    // Entries from the renderer are never trusted, even if an ID is known.
    files: BTreeMap<String, Choice>,
    reports: BTreeMap<String, ProjectPreview>,
    phrase: Option<String>,
    directory: PathBuf,
}

struct Choice {
    relative: String,
    stamp: Stamp,
}

fn tracked(path: &Path) -> Res<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    for args in [
        &["ls-files", "--stage", "-z"][..],
        &["ls-tree", "-rz", "--name-only", "HEAD", "--"][..],
    ] {
        let out = discovery::plumbing(path, args, None)?;
        if !out.status.success() || !out.stderr.is_empty() {
            return Err("Cannot establish tracked paths".into());
        }
        let data =
            String::from_utf8(out.stdout).map_err(|_| "Unsupported tracked path encoding")?;
        for record in data.split_terminator('\0') {
            let path = if args[0] == "ls-files" {
                let (header, path) = record.split_once('\t').ok_or("Invalid index")?;
                if !header.ends_with(" 0") || header.starts_with("160000 ") {
                    return Err("Conflicts or submodules are protected".into());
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

fn expiration(plan: &CleanupOptions) -> Res<()> {
    if now()? >= plan.expires {
        return Err("Review expired".into());
    }
    Ok(())
}

impl Catalog {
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
        let c = self.detail(&report.id)?.project.candidate;
        if c.kind != DiscoveryKind::Git || c.parent.is_some() {
            return Err("Only independent Git checkouts are supported".into());
        }
        locations::refresh();
        self.live(&c)?;
        if locations::inventory_only(&c.path) {
            return Err("Sync-managed folder is inventory only".into());
        }
        check_keep(&c.path)?;
        if c.path.components().next() != self.home.components().next() {
            return Err("Quarantine must be on the same local volume".into());
        }
        let eligible = policy::eligible(&c, report, mode)?;
        for relative in &eligible {
            check_keep(
                c.path
                    .join(relative)
                    .parent()
                    .ok_or("Missing file parent")?,
            )?;
        }
        let tracked = tracked(&c.path)?;
        Ok(eligible
            .into_iter()
            .filter(|path| {
                let key = path.to_lowercase();
                let prefix = format!("{key}/");
                !tracked.contains(&key)
                    && !key
                        .match_indices('/')
                        .any(|(i, _)| tracked.contains(&key[..i]))
                    && !tracked
                        .range(prefix.clone()..)
                        .next()
                        .is_some_and(|p| p.starts_with(&prefix))
            })
            .collect())
    }

    pub fn cleanup_options(&self, ids: Vec<String>, mode: PreviewMode) -> Res<CleanupOptions> {
        if !cfg!(windows) {
            return Err("Quarantine requires Windows NTFS".into());
        }
        let _guard = self.writer()?;
        self.storage_check()?;
        let snapshot = self.preview(ids, mode)?;
        let operation_id = nonce();
        let directory = self.home.join(format!("quarantine-{operation_id}"));
        let mut pending = Pending {
            plan: CleanupOptions {
                version: 1,
                operation_id,
                expires: snapshot.checked + 300,
                mode,
                entries: vec![],
                exclusions: vec![],
            },
            files: BTreeMap::new(),
            reports: BTreeMap::new(),
            phrase: None,
            directory,
        };
        for report in snapshot.projects {
            let label = report.path.display();
            let eligible = match self.choices(&report, mode) {
                Ok(paths) => paths,
                Err(e) => {
                    pending.plan.exclusions.push(format!("{label}: {e}"));
                    continue;
                }
            };
            for reason in &report.inspection.blockers {
                pending.plan.exclusions.push(format!("{label}: {reason}"))
            }
            for item in &report.inspection.items {
                if !eligible.contains(&item.path) {
                    pending
                        .plan
                        .exclusions
                        .push(format!("{label} / {} — {}", item.path, item.reason));
                }
            }
            for relative in eligible {
                let stamp = match quarantine::stamp(&report.path, &relative) {
                    Ok(s) => s,
                    Err(e) => {
                        pending
                            .plan
                            .exclusions
                            .push(format!("{label} / {relative}: {e}"));
                        continue;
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
                    head: report.head.clone().ok_or("Missing HEAD")?,
                    index_stamp: report
                        .index_stamp
                        .clone()
                        .ok_or("Missing index fingerprint")?,
                    id: id.clone(),
                    checkout_id: report.id.clone(),
                    source,
                    destination: pending.directory.join(format!("{id}.quarantined")),
                    bytes: stamp.bytes,
                    reason,
                });
                pending.files.insert(id, Choice { relative, stamp });
            }
            pending.reports.insert(report.id.clone(), report);
        }
        expiration(&pending.plan)?;
        let result = pending.plan.clone();
        *self.actions.0.lock().map_err(|_| "Review unavailable")? = Some(pending);
        Ok(result)
    }

    fn recheck(&self, p: &Pending) -> Res<()> {
        expiration(&p.plan)?;
        self.storage_check()?;
        let ids = p
            .plan
            .entries
            .iter()
            .map(|e| e.checkout_id.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for report in self.preview(ids, p.plan.mode)?.projects {
            let expected = p.reports.get(&report.id).ok_or("Unexpected checkout")?;
            if serde_json::to_vec(&report).map_err(err)?
                != serde_json::to_vec(expected).map_err(err)?
            {
                return Err("Checkout evidence changed. Nothing moved.".into());
            }
            let paths = self.choices(&report, p.plan.mode)?;
            for entry in p.plan.entries.iter().filter(|e| e.checkout_id == report.id) {
                let file = &p.files[&entry.id];
                if !paths.contains(&file.relative)
                    || quarantine::stamp(&report.path, &file.relative)? != file.stamp
                {
                    return Err("File or ownership changed. Nothing moved.".into());
                }
            }
        }
        expiration(&p.plan)
    }

    pub fn review_cleanup(
        &self,
        operation_id: String,
        selected: Vec<String>,
    ) -> Res<CleanupReview> {
        let _guard = self.writer()?;
        let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
        let p = slot
            .as_mut()
            .filter(|p| p.plan.operation_id == operation_id && p.phrase.is_none())
            .ok_or("No current draft")?;
        let unique: HashSet<_> = selected.iter().collect();
        if selected.is_empty()
            || selected.len() > MAX_FILES
            || unique.len() != selected.len()
            || selected.iter().any(|id| !p.files.contains_key(id))
        {
            return Err(format!(
                "Select 1–{MAX_FILES} distinct files from this draft"
            ));
        }
        let mut pending = slot.take().ok_or("Expired draft")?;
        let p = &mut pending;
        for entry in &p.plan.entries {
            if !unique.contains(&entry.id) {
                p.plan
                    .exclusions
                    .push(format!("Unselected: {}", entry.source.display()));
            }
        }
        p.plan.entries.retain(|e| unique.contains(&e.id));
        self.recheck(p)?;
        let mode = match p.plan.mode {
            PreviewMode::Artifacts => "ARTIFACTS",
            PreviewMode::Squeaky => "SQUEAKY",
        };
        let phrase = format!("QUARANTINE {mode} {} {}", selected.len(), &nonce()[..8]);
        p.phrase = Some(phrase.clone());
        let review = CleanupReview {
            plan: p.plan.clone(),
            phrase,
        };
        *slot = Some(pending);
        Ok(review)
    }

    pub fn apply_cleanup(
        &self,
        operation_id: String,
        confirmation: String,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<ActionReceipt> {
        let _guard = self.writer()?;
        let mut slot = self.actions.0.lock().map_err(|_| "Review unavailable")?;
        if !slot.as_ref().is_some_and(|p| {
            p.plan.operation_id == operation_id && p.phrase.as_ref() == Some(&confirmation)
        }) {
            return Err("No matching confirmed review".into());
        }
        let p = slot.take().ok_or("Review already consumed")?;
        drop(slot);
        self.recheck(&p)?;
        // Pin every selected file before the first move. Parent changes, streams,
        // lock conflicts and identity drift reject the whole preflight.
        let pins = p
            .plan
            .entries
            .iter()
            .map(|e| {
                let choice = &p.files[&e.id];
                quarantine::pin(
                    &p.reports[&e.checkout_id].path,
                    &choice.relative,
                    &choice.stamp,
                )
            })
            .collect::<Res<Vec<_>>>()?;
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
        let mut results = Vec::new();
        let mut stopped = false;
        let mut remaining = p.reports.clone();
        for (index, entry) in p.plan.entries.iter().enumerate() {
            progress(index + 1, p.plan.entries.len(), &entry.checkout_id);
            let report = &p.reports[&entry.checkout_id];
            let result = if stopped {
                Err("Stopped after an earlier failure".into())
            } else {
                (|| {
                    expiration(&p.plan)?;
                    let file = &p.files[&entry.id];
                    let mut fresh = self.preview(vec![report.id.clone()], p.plan.mode)?;
                    let live = fresh.projects.pop().ok_or("Checkout unavailable")?;
                    if serde_json::to_vec(&live).map_err(err)?
                        != serde_json::to_vec(&remaining[&report.id]).map_err(err)?
                        || !self.choices(&live, p.plan.mode)?.contains(&file.relative)
                    {
                        return Err("Boundary, contents or policy changed during apply".into());
                    }
                    let pin = quarantine::pin(&report.path, &file.relative, &file.stamp)?;
                    let item = report
                        .inspection
                        .items
                        .iter()
                        .find(|i| i.path == file.relative && i.decision == "review")
                        .ok_or("Reviewed evidence missing")?;
                    match (item.group.as_str(), p.plan.mode) {
                        ("artifact", _) => (),
                        ("ignored", PreviewMode::Squeaky) => preview::recheck_local_rule(
                            &report.path,
                            &file.relative,
                            item.rule.as_deref().ok_or("Missing reviewed ignore rule")?,
                        )?,
                        _ => return Err("File outside the confirmed cleanup mode".into()),
                    }
                    let state = revision(&report.path)?;
                    if state.head != report.head || Some(state.index) != report.index_stamp {
                        return Err("Git state changed".into());
                    }
                    expiration(&p.plan)?;
                    locations::refresh();
                    if locations::sensitive(&entry.source)
                        || locations::inventory_only(&entry.source)
                    {
                        return Err("Protected location".into());
                    }
                    check_keep(entry.source.parent().ok_or("Missing file parent")?)?;
                    pin.quarantine(&entry.destination)?;
                    // Only account for the exact completed move. Never rediscover
                    // and adopt new work as part of an already reviewed selection.
                    if let Some(report) = remaining.get_mut(&entry.checkout_id) {
                        report
                            .inspection
                            .items
                            .retain(|item| item.path != file.relative);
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
            let (status, message) = match result {
                Ok(()) => ("quarantined", "Moved without replacement".into()),
                Err(reason) => {
                    let status = if stopped { "skipped" } else { "blocked" };
                    stopped = true;
                    (status, reason)
                }
            };
            let row = ReceiptItem {
                entry: entry.clone(),
                status: status.into(),
                message,
            };
            append(&mut ledger, &row).map_err(|_| {
                format!(
                    "Receipt interrupted. Check source and quarantine at {}",
                    p.directory.display()
                )
            })?;
            results.push(row);
        }
        let receipt = ActionReceipt {
            version: p.plan.version,
            operation_id,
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
