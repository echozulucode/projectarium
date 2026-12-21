//! A reviewed change of registration only. Never move a project or adopt a copy.
use super::*;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, serde::Serialize)]
pub struct RelinkPlan {
    pub token: String,
    pub id: String,
    pub previous: PathBuf,
    pub path: PathBuf,
}

struct Review {
    plan: RelinkPlan,
    expires: Instant,
}

#[derive(Default)]
pub(super) struct Session(Mutex<Option<Review>>);

const REVIEW_AGAIN: &str = "Relink review expired or changed. Review the location again.";

impl Catalog {
    fn relink_target(&self, roots: &[Root], id: &str, path: PathBuf) -> Res<(usize, PathBuf)> {
        let index = roots
            .iter()
            .position(|r| r.id == id)
            .ok_or("This project is no longer registered.")?;
        let current = &roots[index];
        if !current.single || current.folders || current.nested {
            return Err("Only individual projects can be relinked.".into());
        }
        let (path, actual) = self.selected_directory(path)?;
        if !(id.starts_with("w-") || id.starts_with("u-")) || actual != id {
            return Err("Choose the original folder on the same volume. Copies and replacements cannot be relinked.".into());
        }
        if current.path == path {
            return Err("This project already uses that location.".into());
        }
        if roots
            .iter()
            .enumerate()
            .any(|(i, root)| i != index && (root.path == path || root.id == id))
        {
            return Err("Another registration conflicts with this location.".into());
        }
        Self::check_individual(&path, id)?;
        Ok((index, path))
    }

    pub fn review_relink(&self, id: &str, path: PathBuf) -> Res<RelinkPlan> {
        let mut pending = self.relink.0.lock().map_err(|_| REVIEW_AGAIN)?;
        *pending = None;
        let roots = self.configured()?;
        let (index, path) = self.relink_target(&roots, id, path)?;
        let plan = RelinkPlan {
            token: uuid::Uuid::new_v4().to_string(),
            id: id.to_owned(),
            previous: roots[index].path.clone(),
            path,
        };
        *pending = Some(Review {
            plan: plan.clone(),
            expires: Instant::now() + Duration::from_secs(300),
        });
        Ok(plan)
    }

    pub fn apply_relink(&self, token: &str) -> Res<Root> {
        let Review { plan, expires } = self
            .relink
            .0
            .lock()
            .map_err(|_| REVIEW_AGAIN)?
            .take()
            .ok_or(REVIEW_AGAIN)?;
        if token != plan.token || Instant::now() >= expires {
            return Err(REVIEW_AGAIN.into());
        }
        if checked_directory(&self.home)? != self.home_id {
            return Err("Catalog storage changed.".into());
        }
        let _guard = self.patient_writer(30)?;
        let mut roots = self.configured()?;
        let (index, path) = self.relink_target(&roots, &plan.id, plan.path.clone())?;
        if roots[index].path != plan.previous || path != plan.path || Instant::now() >= expires {
            return Err(REVIEW_AGAIN.into());
        }
        roots[index].path = path;
        self.save_stale(&roots, &plan.id)?;
        Ok(roots[index].clone())
    }
}

#[test]
fn expired_review_cannot_be_confirmed_or_reused() {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let base = plain_path(temp.path()).unwrap();
    let cat = Catalog::at(base.join("catalog")).unwrap();
    let original = base.join("old");
    let moved = base.join("new");
    fs::create_dir(&original).unwrap();
    let root = cat.add_project(original.clone()).unwrap();
    fs::rename(&original, &moved).unwrap();
    let plan = cat.review_relink(&root.id, moved).unwrap();
    cat.relink.0.lock().unwrap().as_mut().unwrap().expires = Instant::now();
    assert!(cat.apply_relink(&plan.token).is_err());
    assert!(cat.relink.0.lock().unwrap().is_none());
    assert_eq!(cat.roots().unwrap()[0].root.path, original);
}
