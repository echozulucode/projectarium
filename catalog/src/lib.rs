use model::*;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

mod actions;
mod recycle;
pub use actions::CHANGED;
mod history;
pub use history::{CleanupDeletion, CleanupHistory, CleanupMove};
mod archive;
mod codec;
mod keepers;
mod relink;
mod source;
mod trees;
pub use archive::*;
pub use relink::RelinkPlan;
mod evidence;
mod policy;
mod quarantine;
mod redundancy;
mod removal;
pub use removal::{RemovalPlan, RemovalReceipt};

mod watch;
pub use watch::Watcher;

#[derive(Clone)]
pub struct Catalog {
    home: PathBuf,
    home_id: String,
    origin_key: [u8; 32],
    db: PathBuf,
    cancel: Arc<AtomicBool>,
    preservation: Arc<archive::Session>,
    actions: Arc<actions::Session>,
    removal: Arc<removal::Session>,
    relink: Arc<relink::Session>,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn checked_directory(path: &Path) -> Res<String> {
    if !path.is_absolute() || path.parent().is_none() || path.to_str().is_none() {
        return Err("Select a local directory below a filesystem root".into());
    }
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
    {
        return Err("Select a local drive directory".into());
    }
    for part in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = fs::symlink_metadata(part).map_err(err)?;
        if !meta.is_dir() || linked(&meta) {
            return Err("Linked or non-directory component".into());
        }
    }
    identity(path)
}

impl Catalog {
    pub fn home_path(&self) -> &Path {
        &self.home
    }
    pub fn open() -> Res<Self> {
        Self::at(Self::default_home()?)
    }
    /// Read-only automation cannot initialize a new catalog or run migrations.
    pub fn open_existing() -> Res<Self> {
        let home = Self::default_home()?;
        checked_directory(&home)?;
        let home = plain_path(&home)?;
        let db = home.join("catalog.sqlite");
        if !fs::symlink_metadata(&db).is_ok_and(|m| m.is_file() && !linked(&m)) {
            return Err("No existing local catalog".into());
        }
        Self::connect(home, db, false)
    }
    fn default_home() -> Res<PathBuf> {
        let home = std::env::var_os("PROJECTARIUM_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                let base = if cfg!(windows) {
                    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
                } else {
                    std::env::var_os("XDG_DATA_HOME")
                        .map(PathBuf::from)
                        .or_else(|| {
                            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
                        })
                };
                base.map(|b| b.join("com.echozed.projectarium"))
            })
            .ok_or("Missing application data directory")?;
        Ok(home)
    }
    pub fn at(home: PathBuf) -> Res<Self> {
        if !home.is_absolute() || home.parent().is_none() {
            return Err("Invalid catalog home".into());
        }
        fs::create_dir_all(&home).map_err(err)?;
        let home = plain_path(&home)?;
        let db = home.join("catalog.sqlite");
        index::init(&db)?;
        Self::connect(home, db, true)
    }
    fn connect(home: PathBuf, db: PathBuf, initialize: bool) -> Res<Self> {
        Ok(Self {
            origin_key: observations::origin_key(&home, initialize)?,
            home_id: identity(&home)?,
            home,
            db,
            cancel: Arc::default(),
            preservation: Arc::default(),
            actions: Arc::default(),
            removal: Arc::default(),
            relink: Arc::default(),
        })
    }
    fn writer(&self) -> Res<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.home.join("writer.lock"))
            .map_err(err)?;
        file.try_lock()
            .map_err(|_| "Catalog busy. Retry after refresh.".to_string())?;
        Ok(file)
    }
    fn configured(&self) -> Res<Vec<Root>> {
        match fs::read(self.home.join("roots.json")) {
            Ok(data) => serde_json::from_slice(&data).map_err(err),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(err(e)),
        }
    }
    fn save(&self, roots: &[Root]) -> Res<()> {
        let mut f = tempfile::NamedTempFile::new_in(&self.home).map_err(err)?;
        f.write_all(&serde_json::to_vec_pretty(roots).map_err(err)?)
            .map_err(err)?;
        f.as_file().sync_all().map_err(err)?;
        f.persist(self.home.join("roots.json")).map_err(err)?;
        Ok(())
    }
    pub fn roots(&self) -> Res<Vec<RootState>> {
        let mut roots = self.configured()?;
        roots.retain(|r| !locations::blocked(&r.path));
        index::states(&self.db, &roots)
    }
    pub fn add(&self, path: PathBuf, folders: bool, nested: bool) -> Res<Root> {
        self.configure(path, folders, nested, false)
    }
    pub fn add_project(&self, path: PathBuf) -> Res<Root> {
        self.configure(path, false, false, true)
    }
    fn selected_directory(&self, path: PathBuf) -> Res<(PathBuf, String)> {
        let path = std::path::absolute(path).map_err(err)?;
        locations::refresh();
        if locations::blocked(&path) {
            return Err("Choose a project folder outside protected locations".into());
        }
        checked_directory(&path)?;
        let path = plain_path(&path)?;
        if locations::blocked(&path) {
            return Err("Protected project location".into());
        }
        let id = checked_directory(&path)?;
        if path.starts_with(&self.home) || self.home.starts_with(&path) {
            return Err("Choose a root separate from catalog storage".into());
        }
        Ok((path, id))
    }
    fn check_individual(path: &Path, id: &str) -> Res<()> {
        if SharedPaths::configured().contains(path) {
            return Err("Choose a project outside shared build and cache folders.".into());
        }
        discovery::revalidate_single(&Candidate {
            id: id.to_owned(),
            path: path.to_owned(),
            kind: DiscoveryKind::Folder,
            ..Default::default()
        })
    }
    fn configure(&self, path: PathBuf, folders: bool, nested: bool, single: bool) -> Res<Root> {
        let (path, id) = self.selected_directory(path)?;
        let _guard = self.writer()?;
        let mut roots = self.configured()?;
        if roots.iter().any(|r| r.path == path && r.id != id) {
            return Err("Root identity changed. Forget the old root first.".into());
        }
        if roots.iter().any(|r| r.id == id && r.single != single) {
            return Err(if single {
                "Already a scan root. Forget that root before adding it as one project."
            } else {
                "Already an individual project. Forget it before adding it as a scan root."
            }
            .into());
        }
        if single {
            if roots.iter().any(|r| r.id == id && r.path != path) {
                return Err(
                    "This individual project has moved. Use Relink to review the new location."
                        .into(),
                );
            }
            Self::check_individual(&path, &id)?;
        }
        let root = Root {
            id,
            path,
            folders,
            nested,
            single,
        };
        roots.retain(|r| r.id != root.id);
        roots.push(root.clone());
        self.save_stale(&roots, &root.id)?;
        Ok(root)
    }
    fn save_stale(&self, roots: &[Root], id: &str) -> Res<()> {
        index::mark(
            &self.db,
            &ScanEvent {
                root: id.to_owned(),
                ..Default::default()
            },
        )?;
        self.save(roots)
    }
    pub fn forget(&self, id: &str) -> Res<()> {
        let _guard = self.writer()?;
        let mut roots = self.configured()?;
        let n = roots.len();
        roots.retain(|r| r.id != id);
        if roots.len() == n {
            return Err("Unknown root".into());
        }
        index::forget(&self.db, id)?;
        self.save(&roots)
    }
    pub fn search(&self, q: Query) -> Res<Vec<ProjectSummary>> {
        let mut rows = index::search(&self.db, &q)?;
        let roots = self.visible_roots()?;
        rows.retain_mut(|p| {
            Self::visible(p, &roots) && q.root.as_ref().is_none_or(|id| p.roots.contains(id))
        });
        Ok(rows)
    }
    pub fn detail(&self, id: &str) -> Res<Detail> {
        let mut d = index::detail(&self.db, id)?;
        if !Self::visible(&mut d.project, &self.visible_roots()?) {
            return Err("Project unavailable".into());
        }
        Ok(d)
    }
    fn visible_roots(&self) -> Res<Vec<Root>> {
        Ok(self
            .configured()?
            .into_iter()
            .filter(|r| !locations::blocked(&r.path))
            .collect())
    }
    fn visible(p: &mut ProjectSummary, roots: &[Root]) -> bool {
        p.roots.retain(|id| {
            roots.iter().any(|r| {
                r.id == *id
                    && if r.single {
                        p.candidate.kind == DiscoveryKind::Folder
                            && p.candidate.id == r.id
                            && p.candidate.path == r.path
                    } else {
                        p.candidate.path.starts_with(&r.path)
                    }
            })
        });
        !p.roots.is_empty() && !locations::blocked(&p.candidate.path)
    }
    pub fn root_folder(&self, id: &str) -> Res<PathBuf> {
        locations::refresh();
        let state = self
            .roots()?
            .into_iter()
            .find(|s| s.root.id == id && s.last.outcome == ScanOutcome::Complete)
            .ok_or("Location unavailable. Refresh first.")?;
        let path = state.root.path;
        if checked_directory(&path)? != id || plain_path(&path)? != path {
            return Err("Location changed. Refresh first.".into());
        }
        Ok(path)
    }
    pub fn folder(&self, id: &str) -> Res<PathBuf> {
        let p = self.detail(id)?.project;
        let path = p.candidate.path;
        if p.stale
            || !self.configured()?.iter().any(|r| {
                p.roots.contains(&r.id)
                    && path.starts_with(&r.path)
                    && checked_directory(&r.path).as_ref() == Ok(&r.id)
            })
            || checked_directory(&path)? != id
            || plain_path(&path)? != path
        {
            return Err("Location changed or stale. Refresh first.".into());
        }
        Ok(path)
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release)
    }
    pub fn scan(
        &self,
        id: Option<String>,
        force: bool,
        progress: &Progress<'_>,
    ) -> Res<Vec<ScanEvent>> {
        let _guard = self.writer()?;
        self.cancel.store(false, Ordering::Release);
        locations::refresh();
        let mut roots = self.visible_roots()?;
        if let Some(id) = id {
            roots.retain(|r| r.id == id);
            if roots.is_empty() {
                return Err("Unknown root".into());
            }
        }
        let mut events = vec![];
        for root in roots {
            let mut event = ScanEvent {
                root: root.id.clone(),
                outcome: ScanOutcome::Scanning,
                ..Default::default()
            };
            index::mark(&self.db, &event)?;
            progress(event.clone());
            let batch = if self.cancel.load(Ordering::Acquire) {
                event.outcome = ScanOutcome::Canceled;
                Batch {
                    event,
                    ..Default::default()
                }
            } else if checked_directory(&root.path).as_ref() != Ok(&root.id)
                || (root.single && SharedPaths::configured().contains(&root.path))
            {
                event.outcome = ScanOutcome::Unavailable;
                event.message = "Root missing, linked, shared or replaced".into();
                Batch {
                    event,
                    ..Default::default()
                }
            } else {
                discovery::scan(
                    &root,
                    std::slice::from_ref(&self.home),
                    &self.cancel,
                    progress,
                )
            };
            let done = index::publish(&self.db, &root, batch, force, &self.cancel, progress)?;
            progress(done.clone());
            events.push(done);
        }
        Ok(events)
    }
}

mod observations;
