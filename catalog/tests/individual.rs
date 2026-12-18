//! Individual membership must not change discovery policy for neighboring trees.
use catalog::Catalog;
use model::{DiscoveryKind, Query, ScanOutcome};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Fixture {
    cat: Catalog,
    home: PathBuf,
    library: PathBuf,
    art: PathBuf,
    _temp: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let base = model::plain_path(temp.path()).unwrap();
        let home = base.join("state");
        let library = base.join("Studio café");
        let art = library.join("Aurora & 二");
        fs::create_dir_all(art.join("Empty sketches")).unwrap();
        fs::write(art.join("Sketch λ.psd"), [0, 128, 255, 0, 5]).unwrap();
        Self {
            cat: Catalog::at(home.clone()).unwrap(),
            home,
            library,
            art,
            _temp: temp,
        }
    }

    fn add(&self) -> String {
        let root = self.cat.add_project(self.art.clone()).unwrap();
        assert!(root.single && !root.folders && !root.nested);
        assert_eq!(root.path, self.art);
        assert_eq!(root.id, model::identity(&self.art).unwrap());
        root.id
    }
}

fn git_init(path: &Path, bare: bool) {
    fs::create_dir_all(path).unwrap();
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", path.join(".empty-config"))
        .args(["init", "-q", "--template="]);
    if bare {
        cmd.arg("--bare");
    }
    assert!(cmd.output().unwrap().status.success());
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<[u8; 32]>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = path.symlink_metadata().unwrap();
            assert!(!model::linked(&meta));
            let digest = if meta.is_dir() {
                pending.push(path.clone());
                None
            } else {
                assert!(meta.is_file());
                Some(Sha256::digest(fs::read(&path).unwrap()).into())
            };
            files.insert(path.strip_prefix(root).unwrap().to_owned(), digest);
        }
    }
    files
}

fn refresh(cat: &Catalog) {
    let events = cat.scan(None, false, &|_| {}).unwrap();
    assert!(!events.is_empty());
    for event in events {
        assert_eq!(event.outcome, ScanOutcome::Complete, "{}", event.message);
    }
}

#[test]
fn markerless_project_is_searchable_without_discovering_children_or_siblings() {
    let f = Fixture::new();
    git_init(&f.art.join("child repository"), false);
    git_init(&f.library.join("sibling repository"), false);
    fs::write(f.art.join("Empty sketches/README.md"), "secretword").unwrap();
    let before = snapshot(&f.library);
    let id = f.add();
    refresh(&f.cat);
    assert!(f.cat.add(f.art.clone(), true, true).is_err());
    drop(f.cat);
    let cat = Catalog::at(f.home).unwrap();
    let roots = cat.roots().unwrap();
    assert_eq!(roots.len(), 1);
    assert!(roots[0].root.single);
    let find = |text: &str| {
        cat.search(Query {
            text: text.into(),
            ..Query::default()
        })
        .unwrap()
    };
    assert_eq!(find("uror").len(), 1);
    assert!(find("secretword").is_empty());
    refresh(&cat);
    let rows = find("");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].candidate.id, id);
    assert_eq!(rows[0].candidate.kind, DiscoveryKind::Folder);
    assert_eq!(cat.folder(&id).unwrap(), f.art);
    assert_eq!(snapshot(&f.library), before);
    fs::write(f.art.join("README.md"), "newsketchword").unwrap();
    let after = snapshot(&f.library);
    refresh(&cat);
    assert_eq!(find("newsketchword")[0].candidate.id, id);
    assert_eq!(snapshot(&f.library), after);
}

#[test]
fn legacy_recursive_root_and_individual_project_keep_separate_memberships() {
    let f = Fixture::new();
    fs::write(f.art.join("README.md"), "paper study").unwrap();
    let before = snapshot(&f.library);
    let root = f.cat.add(f.library.clone(), true, false).unwrap();
    refresh(&f.cat);
    drop(f.cat);
    // The persisted root schema before individual projects had no single flag.
    let config = f.home.join("roots.json");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    json[0].as_object_mut().unwrap().remove("single");
    fs::write(&config, serde_json::to_vec(&json).unwrap()).unwrap();
    let cat = Catalog::at(f.home).unwrap();
    assert!(!cat.roots().unwrap()[0].root.single);
    assert!(cat.add_project(f.library.clone()).is_err());
    let single = cat.add_project(f.art.clone()).unwrap();
    refresh(&cat);
    let rows = cat.search(Query::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].candidate.id, single.id);
    assert_eq!(rows[0].roots.len(), 2);
    for membership in [&root.id, &single.id] {
        assert!(rows[0].roots.contains(membership));
    }
    cat.forget(&single.id).unwrap();
    assert_eq!(
        cat.detail(&single.id).unwrap().project.roots,
        std::slice::from_ref(&root.id)
    );
    cat.add_project(f.art.clone()).unwrap();
    refresh(&cat);
    cat.forget(&root.id).unwrap();
    assert_eq!(
        cat.detail(&single.id).unwrap().project.roots,
        std::slice::from_ref(&single.id)
    );
    cat.forget(&single.id).unwrap();
    assert!(cat.search(Query::default()).unwrap().is_empty());
    assert_eq!(snapshot(&f.library), before);
}

#[test]
fn missing_and_replaced_folders_do_not_gain_the_previous_identity() {
    let f = Fixture::new();
    let id = f.add();
    refresh(&f.cat);
    #[cfg(windows)]
    let plan = f.cat.archive_plan(&id, &|_| {}).unwrap();
    let before = snapshot(&f.art);
    let original = f.library.join("offline");
    fs::rename(&f.art, &original).unwrap();
    for replaced in [false, true] {
        if replaced {
            fs::create_dir(&f.art).unwrap();
            fs::write(f.art.join("README.md"), "replacement").unwrap();
            assert_ne!(model::identity(&f.art).unwrap(), id);
            assert!(f.cat.add_project(f.art.clone()).is_err());
            #[cfg(windows)]
            {
                assert!(f.cat.archive_apply(&plan.id, vec![], &|_| {}).is_err());
                assert!(!plan.destination.exists());
            }
        }
        let event = f.cat.scan(Some(id.clone()), true, &|_| {}).unwrap();
        assert_eq!(event[0].outcome, ScanOutcome::Unavailable);
        let rows = f.cat.search(Query::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].stale);
        assert_eq!(rows[0].candidate.id, id);
        assert!(f.cat.folder(&id).is_err());
        assert!(f.cat.archive_plan(&id, &|_| {}).is_err());
        assert_eq!(snapshot(&original), before);
    }
    assert_eq!(fs::read(f.art.join("README.md")).unwrap(), b"replacement");
    fs::rename(&f.art, f.library.join("other")).unwrap();
    fs::rename(original, &f.art).unwrap();
    refresh(&f.cat);
    assert_eq!(f.cat.folder(&id).unwrap(), f.art);
}

#[test]
fn git_boundaries_and_catalog_storage_are_not_folder_projects() {
    let f = Fixture::new();
    git_init(&f.art, false);
    let bare = f.library.join("bare.git");
    git_init(&bare, true);
    let broken = f.library.join("broken");
    fs::create_dir(&broken).unwrap();
    fs::write(broken.join(".git"), "gitdir: missing").unwrap();
    let before = snapshot(&f.library);
    for denied in [
        &f.art,
        &f.art.join("Empty sketches"),
        &bare,
        &broken,
        &f.home,
    ] {
        assert!(f.cat.add_project(denied.clone()).is_err(), "{denied:?}");
    }
    assert!(f.cat.roots().unwrap().is_empty());
    assert_eq!(snapshot(&f.library), before);
}

#[test]
fn later_git_boundary_invalidates_an_individual_folder() {
    let f = Fixture::new();
    let id = f.add();
    refresh(&f.cat);
    git_init(&f.library, false);
    let before = snapshot(&f.library);
    assert!(f.cat.archive_plan(&id, &|_| {}).is_err());
    f.cat.scan(None, false, &|_| {}).unwrap();
    assert!(f
        .cat
        .search(Query::default())
        .unwrap()
        .iter()
        .all(|row| row.stale));
    assert!(f.cat.archive_plan(&id, &|_| {}).is_err());
    assert_eq!(snapshot(&f.library), before);
}

#[cfg(windows)]
#[test]
fn generated_folders_and_links_are_excluded() {
    let f = Fixture::new();
    let generated = f.library.join("node_modules/child");
    fs::create_dir_all(&generated).unwrap();
    assert!(f.cat.add_project(generated).is_err());
    let link = f.library.join("alias");
    match std::os::windows::fs::symlink_dir(&f.art, &link) {
        Ok(()) => {
            assert!(f.cat.add_project(link.clone()).is_err());
            assert!(f.cat.add_project(link.join("Empty sketches")).is_err());
        }
        Err(e) if e.raw_os_error() == Some(1314) => {
            eprintln!("Symbolic-link privilege unavailable")
        }
        Err(e) => panic!("{e}"),
    }
    assert!(f.cat.roots().unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn full_artwork_archive_restores_separately_and_never_offers_cleanup() {
    use model::PreviewMode;
    let f = Fixture::new();
    let before = snapshot(&f.art);
    let id = f.add();
    refresh(&f.cat);
    assert_eq!(f.cat.observe(&id, 6).unwrap().git.remote, "not_applicable");
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let options = f.cat.cleanup_options(vec![id.clone()], mode).unwrap();
        assert!(options.entries.is_empty() && !options.exclusions.is_empty());
    }
    let plan = f.cat.archive_plan(&id, &|_| {}).unwrap();
    assert!(plan.git.is_none() && plan.optional.is_empty());
    let receipt = f.cat.archive_apply(&plan.id, vec![], &|_| {}).unwrap();
    assert!(receipt.excluded.is_empty() && f.cat.verify_archive(&receipt.id).unwrap());
    let restored = f.cat.restore_archive(&receipt.id, &|_| {}).unwrap();
    let copy = &restored.restored[0];
    assert!(copy.starts_with(&f.home));
    assert_eq!(snapshot(copy), before);
    let peer = f.library.join("Another folder");
    fs::create_dir(&peer).unwrap();
    let other = f.cat.add_project(peer).unwrap();
    refresh(&f.cat);
    assert!(f.cat.removal_review(&id, &other.id).is_err());
    f.cat.forget(&other.id).unwrap();
    f.cat.forget(&id).unwrap();
    assert!(f.cat.search(Query::default()).unwrap().is_empty());
    assert_eq!(snapshot(&f.art), before);
}
