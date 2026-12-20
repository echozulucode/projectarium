//! Display inventory only. Persist no operation IDs, destinations or file
//! capabilities. A restored row has no Choices and must pass refresh_draft
//! before selection. Every mutation still goes through live recheck.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;

const FORMAT: &str = "cleanup-1";
const MAX_ROWS: usize = 64;

#[derive(serde::Serialize, serde::Deserialize)]
struct Row {
    report: ProjectPreview,
    entries: Vec<CleanupEntry>,
    warnings: Vec<String>,
    exclusions: Vec<String>,
    cursor: Option<String>,
    #[serde(default)]
    clean_stamp: Option<String>,
    checked: i64,
}
// No expiry on display estimates. Even a matching timestamp cannot
// authorize deletion. A restored row always lacks live Choices.
fn clean_stamp(c: &Candidate) -> Option<String> {
    Some(format!("{:x}", Sha256::digest(analysis::stamp(c).ok()?)))
}
struct Memory {
    mode: PreviewMode,
    generation: u64,
    policy: String,
    row: Row,
    tracked_folder: Option<(PathBuf, String)>,
    // Process-local only, in entry order. A restored row has no live evidence.
    choices: Vec<Choice>,
}

#[derive(Default)]
pub(super) struct Cache(Mutex<VecDeque<Arc<Memory>>>);

impl Cache {
    fn remember(&self, m: Arc<Memory>) {
        if let Ok(mut rows) = self.0.lock() {
            rows.retain(|old| old.mode != m.mode || old.row.report.id != m.row.report.id);
            rows.push_front(m);
            rows.truncate(MAX_ROWS);
        }
    }
}

impl Memory {
    fn merge(&self, p: &mut Pending) {
        let r = &self.row;
        p.plan.warnings.extend_from_slice(&r.warnings);
        p.plan.exclusions.extend_from_slice(&r.exclusions);
        p.reports.insert(r.report.id.clone(), r.report.clone());
        for (i, entry) in r.entries.iter().enumerate() {
            let mut e = entry.clone();
            e.id = nonce();
            e.destination = p.directory.join(format!("{}.quarantined", e.id));
            if let Some(choice) = self.choices.get(i) {
                p.files.insert(e.id.clone(), choice.clone());
            }
            p.plan.entries.push(e);
        }
    }
}

impl Catalog {
    pub fn warm_cleanup(&self, ids: Vec<String>, mode: PreviewMode) -> Res<()> {
        self.inventory(ids, mode, |_, _, _| {}).map(|_| ())
    }

    pub fn cleanup_inventory(
        &self,
        ids: Vec<String>,
        mode: PreviewMode,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<(CleanupOptions, PreviewPlan, usize)> {
        let _guard = self.action_lock()?;
        let (pending, snapshot, hits) =
            self.measured_stage("cleanup.review", || self.inventory(ids, mode, progress))?;
        let (options, snapshot) = self.publish(pending, snapshot)?;
        Ok((options, snapshot, hits))
    }

    fn inventory(
        &self,
        ids: Vec<String>,
        mode: PreviewMode,
        progress: impl Fn(usize, usize, &str),
    ) -> Res<(Pending, PreviewPlan, usize)> {
        if !cfg!(windows) {
            return Err("Quarantine requires Windows NTFS".into());
        }
        self.storage_check()?;
        let mut seen = HashSet::new();
        let ids = ids
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect::<Vec<_>>();
        if ids.is_empty() || ids.len() > evidence::MAX_CLEANUP {
            return Err(format!("Select 1 to {} checkouts", evidence::MAX_CLEANUP));
        }
        let policy = format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&(
                    "whole-cache-v3",
                    self.configured()?,
                    SharedPaths::configured()
                ))
                .map_err(err)?
            )
        );
        let mut pending = self.empty_review(mode)?;
        let mut hits = 0;
        let mut snapshot = PreviewPlan {
            version: 1,
            operation_id: nonce(),
            checked: now()?,
            expires: pending.plan.expires,
            mode,
            projects: vec![],
        };
        for batch in ids.chunks(REVIEW_WORKERS) {
            progress(snapshot.projects.len() + 1, ids.len(), &batch[0]);
            let results = inspect_batch(batch, |id| self.inventory_project(id, mode, &policy))?;
            for (n, (id, (m, reused))) in batch.iter().zip(results).enumerate() {
                if n > 0 {
                    progress(snapshot.projects.len() + 1, ids.len(), id);
                }
                self.count("cleanup.project", |v| {
                    if reused {
                        v.reused += 1
                    } else {
                        v.measured += 1
                    }
                });
                hits += usize::from(reused);
                snapshot.checked = snapshot.checked.min(m.row.checked);
                snapshot.projects.push(m.row.report.clone());
                m.merge(&mut pending);
                if let Some(folder) = &m.tracked_folder {
                    pending.tracked_folders.insert(id.clone(), folder.clone());
                }
            }
        }
        Ok((pending, snapshot, hits))
    }

    fn inventory_project(
        &self,
        id: &str,
        mode: PreviewMode,
        policy: &str,
    ) -> Res<(Arc<Memory>, bool)> {
        let c = self.detail(id)?.project.candidate;
        let root = &c.path;
        let cache = &self.actions.3;
        let generation = self.dirty.generation();
        let covered = self.dirty.covered(root);
        let valid = self.folder(id).as_ref() == Ok(root)
            && check_keep(root).is_ok()
            && !locations::inventory_only(root)
            && !SharedPaths::configured().contains(root)
            && c.kind == DiscoveryKind::Git
            && c.parent.is_none();
        let kind = format!("{FORMAT}-{mode:?}");
        let mut hints = BTreeMap::new();
        if valid && covered {
            let previous = cache
                .0
                .lock()
                .map_err(|_| "Inventory unavailable")?
                .iter()
                .filter(|m| {
                    m.row.report.id == id && m.row.report.path == *root && m.policy == policy
                })
                .cloned()
                .collect::<Vec<_>>();
            if let Some(m) = previous.iter().find(|m| m.mode == mode) {
                if !self.dirty.changed(root, m.generation) {
                    return Ok((m.clone(), true));
                }
            } else if let Ok(Some(saved)) = index::cache_get(&self.db, id, &kind) {
                if saved.stamp == policy {
                    if let Ok(row) = serde_json::from_str::<Row>(&saved.value) {
                        // Only live Git evidence can register an Explorer destination.
                        // Rebuild Clean reviews that expose tracked-file navigation.
                        if (mode != PreviewMode::Artifacts
                            || tracked_relative(&row.report).is_none())
                            && row.report.id == id
                            && row.entries.iter().all(|e| {
                                e.checkout_id == id
                                    && e.source.starts_with(root)
                                    && e.id.is_empty()
                                    && e.destination.as_os_str().is_empty()
                            })
                            && row.report.path == *root
                            && match mode {
                                PreviewMode::Artifacts => row
                                    .clean_stamp
                                    .as_ref()
                                    .is_some_and(|s| clean_stamp(&c).as_ref() == Some(s)),
                                PreviewMode::Squeaky => row
                                    .cursor
                                    .as_ref()
                                    .is_some_and(|cursor| journal::unchanged(root, cursor)),
                            }
                            && !self.dirty.changed(root, generation)
                        {
                            let m = Arc::new(Memory {
                                mode,
                                generation,
                                policy: policy.into(),
                                row,
                                tracked_folder: None,
                                choices: vec![],
                            });
                            cache.remember(m.clone());
                            return Ok((m, true));
                        }
                    }
                }
            }
            for m in previous {
                for choice in &m.choices {
                    if let Evidence::Directory(tree) = &choice.stamp {
                        if tree.is_unit()
                            && !self
                                .dirty
                                .changed(&root.join(&choice.relative), m.generation)
                        {
                            hints
                                .entry(choice.relative.clone())
                                .or_insert_with(|| tree.clone());
                        }
                    }
                }
            }
        }
        let start = std::time::Instant::now();
        let checked = now()?;
        let cursor = if valid && mode == PreviewMode::Squeaky {
            self.measured_stage("cleanup.journal", || Ok(journal::capture(root)))?
        } else {
            None
        };
        let clean_stamp = if valid && mode == PreviewMode::Artifacts {
            clean_stamp(&c)
        } else {
            None
        };
        // One metadata pass supplies both size and membership. On a veto
        // fall back to the ordinary preview to preserve its blocker details.
        let mut sizes = |relative: &str| {
            if let Some(t) = hints.get(relative) {
                return Some(t.bytes);
            }
            if !valid {
                return None;
            }
            let t = self
                .measured_stage("cleanup.unit", || {
                    trees::inspect_environment(root, relative, true)
                })
                .ok()?;
            let bytes = t.bytes;
            hints.insert(relative.to_owned(), t);
            Some(bytes)
        };
        let mut report = ProjectPreview {
            id: id.into(),
            path: root.clone(),
            head: None,
            index_stamp: None,
            inspection: Inspection::default(),
        };
        match self.measured_stage("cleanup.preview", || {
            self.inspect_inventory(&c, mode, &mut sizes)
        }) {
            Ok((stamp, inspection)) => {
                report.head = stamp.head;
                report.index_stamp = Some(stamp.index);
                report.inspection = inspection;
            }
            Err(reason) => report.inspection.blockers.push(reason),
        }
        let mut p = self.empty_review(mode)?;
        self.measured_stage("cleanup.choices", || {
            self.append_project(&mut p, &report, &hints)
        })?;
        let mut choices = vec![];
        for entry in &mut p.plan.entries {
            choices.push(p.files.remove(&entry.id).ok_or("Missing choice")?);
            entry.id.clear();
            entry.destination.clear();
        }
        let row = Row {
            report,
            entries: p.plan.entries,
            warnings: p.plan.warnings,
            exclusions: p.plan.exclusions,
            cursor,
            clean_stamp,
            checked,
        };
        let m = Arc::new(Memory {
            mode,
            generation,
            policy: policy.into(),
            row,
            tracked_folder: p.tracked_folders.remove(id),
            choices,
        });
        if valid
            && p.reports.contains_key(id)
            && (!m.row.entries.is_empty() || m.row.report.inspection.blockers.is_empty())
            && !self.dirty.changed(root, generation)
        {
            if let Ok(value) = serde_json::to_string(&m.row) {
                let _ = index::cache_put(
                    &self.db,
                    id,
                    &kind,
                    &index::Cached {
                        stamp: policy.into(),
                        measured: checked,
                        ms: start.elapsed().as_millis() as u64,
                        value,
                    },
                );
            }
            if covered {
                cache.remember(m.clone());
            }
        }
        Ok((m, false))
    }
}
