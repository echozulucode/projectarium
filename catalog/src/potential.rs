//! Saved cleanup potential for the Most space filter. Reads saved estimates
//! only: it starts no review, inspection, walk or Git process, and nothing
//! here can authorize an action.
use super::*;
use std::collections::{BTreeMap, HashSet};

impl Catalog {
    /// Saved Clean and Deep clean estimates for every listed project.
    pub fn cleanup_potential(&self) -> Res<Vec<CleanupPotential>> {
        let pending: HashSet<String> = self.pending()?.into_iter().map(|p| p.id).collect();
        let mut out = BTreeMap::<String, CleanupPotential>::new();
        for (id, _, saved) in index::cache_all(&self.db, "output")? {
            let Ok(bytes) = serde_json::from_str::<u64>(&saved.value) else {
                continue;
            };
            let p = out.entry(id.clone()).or_default();
            p.clean = Some(bytes);
            p.clean_checked = Some(saved.measured);
        }
        // The newest saved review per scope. A blocked marker and a review row
        // for the same scope are alternatives: the later one wins.
        let mut reviews = BTreeMap::<(String, bool), (u64, bool, i64)>::new();
        for (id, mode, bytes, blocked, checked) in actions::saved_totals(&self.db)? {
            let key = (id, mode == PreviewMode::Squeaky);
            if reviews.get(&key).is_none_or(|old| old.2 <= checked) {
                reviews.insert(key, (bytes, blocked, checked));
            }
        }
        for ((id, deep), (bytes, blocked, checked)) in reviews {
            let p = out.entry(id).or_default();
            if deep {
                p.deep = Some(bytes);
                p.deep_checked = Some(checked);
                p.blocked = blocked;
            } else if p.clean_checked.is_none_or(|at| at <= checked) {
                // A Clean review counts only eligible folders, so it replaces
                // an older apparent size (tracked output is not offered).
                p.clean = Some(bytes);
                p.clean_checked = Some(checked);
                p.blocked = blocked; // a later Deep clean entry overrides
            }
        }
        let listed: HashSet<String> = self
            .search(Query::default())?
            .into_iter()
            .filter(|r| !r.stale)
            .map(|r| r.candidate.id)
            .collect();
        Ok(out
            .into_iter()
            .filter(|(id, _)| listed.contains(id))
            .map(|(id, mut p)| {
                p.pending = pending.contains(&id);
                p.id = id;
                p
            })
            .collect())
    }

    /// After Projectarium's own cleanup of these projects was measured
    /// again, drop the "changed" marks its deletions caused, so the next
    /// pass does not check them a second time (PA-I72). Marks for README,
    /// license or Git changes stay.
    pub fn settle_own_changes(&self, ids: &[String]) -> Res<()> {
        let through = self.pass_time()?;
        let own: Vec<String> = self
            .pending()?
            .into_iter()
            .filter(|p| p.reason == "changed" && ids.contains(&p.id))
            .map(|p| p.id)
            .collect();
        if !own.is_empty() {
            index::pending_clear(&self.db, &own, through)?;
        }
        Ok(())
    }

    /// Projects waiting for the next scheduled or explicit pass.
    pub fn pending(&self) -> Res<Vec<PendingProject>> {
        Ok(index::pending_list(&self.db)?
            .into_iter()
            .map(|(id, since, latest, reason)| PendingProject {
                id,
                since,
                latest,
                reason,
            })
            .collect())
    }
}

impl Catalog {
    /// Record that saved display results for these projects are out of date
    /// and drop in-memory reuse for them. Safety evidence is invalidated
    /// separately and immediately by the watcher and the action engine.
    pub fn mark_pending(&self, ids: &[String], reason: &str) -> Res<()> {
        index::pending_add(&self.db, ids, reason)?;
        self.changed(ids.iter().cloned());
        Ok(())
    }

    /// Handle pending projects now (the scheduled pass, or an explicit
    /// request): recheck catalog details of projects marked `metadata`,
    /// clear the marks handled and return every handled id, whose activity
    /// and sizes the app measures again. Saved analysis for these ids is
    /// already not reused (`mark_pending`). A mark made during the pass, or
    /// one whose recheck failed because the catalog was busy, stays pending.
    pub fn run_pending(&self, progress: &Progress<'_>) -> Res<Vec<String>> {
        let through = self.pass_time()?;
        // `done` is returned for measuring; `cleared` also holds projects
        // that left the catalog.
        let (mut done, mut cleared) = (Vec::new(), Vec::new());
        let rescan = |roots: &[RootId]| {
            roots
                .iter()
                .all(|root| self.scan(Some(root.clone()), false, progress).is_ok())
        };
        for p in self.pending()? {
            let Ok(project) = self.detail(&p.id).map(|d| d.project) else {
                cleared.push(p.id);
                continue;
            };
            let path = &project.candidate.path;
            // Gone: drop it without a scan. Replaced or unreadable: its root
            // decides. Then nothing is left to measure.
            if checked_directory(path).as_ref() != Ok(&p.id) {
                let settled = if fs::symlink_metadata(path).is_err() {
                    self.remove_missing_below(path).is_ok()
                } else {
                    rescan(&project.roots)
                };
                if settled {
                    cleared.push(p.id);
                }
                continue;
            }
            if p.reason == "metadata" {
                match self.refresh_project(&p.id, progress) {
                    Ok(_) => {}
                    Err(e) if e.starts_with("Catalog busy") => continue,
                    // An individual project, or a root that is unavailable.
                    Err(_) if !rescan(&project.roots) => continue,
                    Err(_) => {}
                }
            }
            done.push(p.id);
        }
        cleared.extend(done.iter().cloned());
        index::pending_clear(&self.db, &cleared, through)?;
        Ok(done)
    }
}
