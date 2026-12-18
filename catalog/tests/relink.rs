//! All renames simulate external activity in a disposable library.
use catalog::Catalog;
use model::{Query, ScanOutcome};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Option<[u8; 32]>> {
    let mut result = BTreeMap::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(base) = pending.pop() {
        for e in fs::read_dir(base).unwrap() {
            let path = e.unwrap().path();
            let meta = path.symlink_metadata().unwrap();
            assert!(!model::linked(&meta));
            let hash = if meta.is_dir() {
                pending.push(path.clone());
                None
            } else {
                assert!(meta.is_file());
                Some(Sha256::digest(fs::read(&path).unwrap()).into())
            };
            result.insert(path.strip_prefix(dir).unwrap().to_owned(), hash);
        }
    }
    result
}

struct Fixture {
    cat: Catalog,
    original: PathBuf,
    moved: PathBuf,
    id: String,
    _temp: tempfile::TempDir,
}

impl Fixture {
    fn moved() -> Self {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let base = model::plain_path(temp.path()).unwrap();
        let cat = Catalog::at(base.join("state")).unwrap();
        let original = base.join("Artwork & 二");
        let moved = base.join("Studio café").join("Illustrations");
        fs::create_dir_all(original.join("empty")).unwrap();
        fs::create_dir(moved.parent().unwrap()).unwrap();
        fs::write(original.join("artwork.psd"), [0, 255, 8, 1]).unwrap();
        let id = cat.add_project(original.clone()).unwrap().id;
        assert_eq!(
            cat.scan(None, false, &|_| {}).unwrap()[0].outcome,
            ScanOutcome::Complete
        );
        fs::rename(&original, &moved).unwrap();
        Self {
            cat,
            original,
            moved,
            id,
            _temp: temp,
        }
    }

    fn unchanged(&self) {
        let roots = self.cat.roots().unwrap();
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].root.path, self.original);
        assert_eq!(roots[0].root.id, self.id);
    }
}

#[test]
fn confirmed_rename_is_one_shot_and_refreshes_under_the_same_id() {
    let f = Fixture::moved();
    let before = snapshot(&f.moved);
    assert_eq!(
        f.cat.scan(None, false, &|_| {}).unwrap()[0].outcome,
        ScanOutcome::Unavailable
    );
    assert!(f.cat.add_project(f.moved.clone()).is_err());
    let plan = f.cat.review_relink(&f.id, f.moved.clone()).unwrap();
    assert_eq!(plan.id, f.id);
    assert_eq!(plan.previous, f.original);
    assert_eq!(plan.path, f.moved);
    f.unchanged();
    let result = f.cat.clone().apply_relink(&plan.token).unwrap();
    assert!(result.single && !result.nested && !result.folders);
    assert_eq!((result.id, result.path), (f.id.clone(), f.moved.clone()));
    assert!(f.cat.apply_relink(&plan.token).is_err());
    assert_eq!(f.cat.roots().unwrap()[0].last.outcome, ScanOutcome::Stale);
    assert!(f.cat.folder(&f.id).is_err());
    assert_eq!(
        f.cat.scan(Some(f.id.clone()), false, &|_| {}).unwrap()[0].outcome,
        ScanOutcome::Complete
    );
    let home = f.cat.home_path().to_owned();
    drop(f.cat);
    let reopened = Catalog::at(home).unwrap();
    assert_eq!(reopened.folder(&f.id).unwrap(), f.moved);
    let rows = reopened
        .search(Query {
            text: "illustrat".into(),
            ..Query::default()
        })
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].candidate.id, f.id);
    assert!(!rows[0].stale);
    assert!(!f.original.exists());
    assert_eq!(snapshot(&f.moved), before);
}

#[test]
fn abandoned_or_invalid_reviews_do_not_change_the_registration() {
    let f = Fixture::moved();
    let first = f.cat.review_relink(&f.id, f.moved.clone()).unwrap();
    let second = f.cat.review_relink(&f.id, f.moved.clone()).unwrap();
    assert_ne!(first.token, second.token);
    assert!(f.cat.apply_relink(&first.token).is_err());
    assert!(f.cat.apply_relink(&second.token).is_err());
    let draft = f.cat.review_relink(&f.id, f.moved.clone()).unwrap();
    let other = Catalog::at(f.cat.home_path().to_owned()).unwrap();
    assert!(other.apply_relink(&draft.token).is_err());
    f.unchanged();
    other.forget(&f.id).unwrap();
    assert!(f.cat.apply_relink(&draft.token).is_err());
    assert!(f.cat.roots().unwrap().is_empty());
    assert!(f.moved.is_dir() && !f.original.exists());
}

#[test]
fn identical_copy_and_replacement_after_review_are_rejected() {
    let f = Fixture::moved();
    let copy = f.moved.with_file_name("Identical");
    fs::create_dir_all(copy.join("empty")).unwrap();
    fs::copy(f.moved.join("artwork.psd"), copy.join("artwork.psd")).unwrap();
    let before = snapshot(&f.moved);
    assert_eq!(snapshot(&copy), before);
    assert!(f.cat.review_relink(&f.id, copy.clone()).is_err());
    let draft = f.cat.review_relink(&f.id, f.moved.clone()).unwrap();
    let saved = f.moved.with_file_name("Saved");
    fs::rename(&f.moved, &saved).unwrap();
    fs::rename(copy, &f.moved).unwrap();
    assert!(f.cat.apply_relink(&draft.token).is_err());
    assert_eq!(snapshot(&saved), before);
    assert_eq!(snapshot(&f.moved), before);
    f.unchanged();
}

#[test]
fn new_git_boundary_blocks_confirmation_and_review() {
    let f = Fixture::moved();
    let draft = f.cat.review_relink(&f.id, f.moved.clone()).unwrap();
    let parent = f.moved.parent().unwrap();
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
    assert!(git
        .current_dir(parent)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", parent.join(".fixture-empty"))
        .args(["init", "-q", "--template="])
        .output()
        .unwrap()
        .status
        .success());
    let before = snapshot(parent);
    assert!(f.cat.apply_relink(&draft.token).is_err());
    assert!(f.cat.review_relink(&f.id, f.moved.clone()).is_err());
    assert_eq!(snapshot(parent), before);
    f.unchanged();
}

#[test]
fn linked_generated_and_recursive_paths_cannot_be_relinked() {
    let f = Fixture::moved();
    let alias = f.moved.with_file_name("alias");
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_dir(&f.moved, &alias);
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&f.moved, &alias);
    match linked {
        Ok(()) => assert!(f.cat.review_relink(&f.id, alias).is_err()),
        #[cfg(windows)]
        Err(e) if e.raw_os_error() == Some(1314) => {
            eprintln!("Symbolic-link privilege unavailable")
        }
        Err(e) => panic!("{e}"),
    }
    let generated = f.moved.with_file_name("node_modules");
    fs::rename(&f.moved, &generated).unwrap();
    assert!(f.cat.review_relink(&f.id, generated.clone()).is_err());
    f.unchanged();
    f.cat.forget(&f.id).unwrap();
    fs::rename(generated, &f.original).unwrap();
    let root = f.cat.add(f.original.clone(), true, false).unwrap();
    fs::rename(&f.original, &f.moved).unwrap();
    assert!(f.cat.review_relink(&root.id, f.moved.clone()).is_err());
    f.unchanged();
}
