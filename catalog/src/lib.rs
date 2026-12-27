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
mod analysis;
mod dirty;
mod journal;
pub use analysis::{AnalysisMetrics, Foreground, KindMetrics, TriggerMetrics};
mod recycle;
pub use actions::{AcceptedCleanup, CHANGED};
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
pub mod holders;
mod policy;
mod quarantine;
mod redundancy;
mod removal;
mod shelf;
pub use removal::{RemovalPlan, RemovalReceipt};
pub use shelf::{
    list_zip, ShelfArchive, ShelfContents, ShelfFile, ShelfListing, ShelfMatch, ShelfPreview,
};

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
    dirty: Arc<dirty::Session>,
    removal: Arc<removal::Session>,
    relink: Arc<relink::Session>,
    analysis: Arc<analysis::Session>,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// Closing the descriptor alone can leave a Linux flock held until a
// concurrent child closes its inherited descriptor during exec.
struct WriterGuard(File);

impl Drop for WriterGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn writer_scope_releases_before_an_inherited_descriptor_closes() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let catalog = Catalog::at(tmp.path().join("state")).unwrap();
    let guard = catalog.writer().unwrap();
    // Like a concurrent fork, another descriptor keeps this open-file
    // description alive after the original descriptor closes.
    let inherited = guard.0.try_clone().unwrap();
    assert!(
        catalog.writer().is_err(),
        "a live writer must block contenders"
    );
    drop(guard);
    let next = catalog
        .writer()
        .expect("a finished writer must release the lock");
    drop(inherited);
    assert!(
        catalog.writer().is_err(),
        "the next writer still owns the lock"
    );
    drop(next);
    assert!(catalog.writer().is_ok());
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
        let cat = Self {
            origin_key: observations::origin_key(&home, initialize)?,
            home_id: identity(&home)?,
            home,
            db,
            cancel: Arc::default(),
            preservation: Arc::default(),
            actions: Arc::default(),
            dirty: Arc::default(),
            removal: Arc::default(),
            relink: Arc::default(),
            analysis: Arc::default(),
        };
        // Marks left by an earlier session keep saved analysis from being
        // reused until the project is measured again.
        if initialize {
            if let Ok(list) = index::pending_list(&cat.db) {
                cat.changed(list.into_iter().map(|p| p.0));
            }
        }
        Ok(cat)
    }
    fn writer(&self) -> Res<WriterGuard> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.home.join("writer.lock"))
            .map_err(err)?;
        file.try_lock()
            .map_err(|_| "Catalog busy. Retry after refresh.".to_string())?;
        Ok(WriterGuard(file))
    }
    /// Cleanup review and execution. Separate from the index writer so a
    /// scan, a watcher refresh or a background check never makes Clean fail
    /// with "Catalog busy"; two cleanups still never overlap, across
    /// processes too. Waits for a running cleanup instead of failing.
    fn action_lock(&self) -> Res<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.home.join("actions.lock"))
            .map_err(err)?;
        let start = std::time::Instant::now();
        loop {
            if file.try_lock().is_ok() {
                return Ok(file);
            }
            if start.elapsed() > std::time::Duration::from_secs(120) {
                return Err("Another cleanup is still running. Try again when it finishes.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    /// Running a confirmed cleanup. Separate from `action_lock`, so a
    /// review can open while a queued cleanup runs (R6.36); runs still
    /// never overlap, across processes too. Waits for a running one.
    fn run_lock(&self) -> Res<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.home.join("runs.lock"))
            .map_err(err)?;
        let start = std::time::Instant::now();
        loop {
            if file.try_lock().is_ok() {
                return Ok(file);
            }
            if start.elapsed() > std::time::Duration::from_secs(600) {
                return Err("Another cleanup is still running. Try again when it finishes.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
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
        let _guard = self.patient_writer(30)?;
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
        let _guard = self.patient_writer(30)?;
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
            let started = index::now();
            let mut event = ScanEvent {
                root: root.id.clone(),
                outcome: ScanOutcome::Scanning,
                started,
                ..Default::default()
            };
            index::mark(&self.db, &event)?;
            progress(event.clone());
            let available = checked_directory(&root.path).as_ref() == Ok(&root.id)
                && !(root.single && SharedPaths::configured().contains(&root.path));
            let mut publisher = index::Publisher::begin(&self.db, &root, force, started)?;
            let found = if self.cancel.load(Ordering::Acquire) {
                event.outcome = ScanOutcome::Canceled;
                event
            } else if !available {
                event.outcome = ScanOutcome::Unavailable;
                event.message = "Root missing, linked, shared or replaced".into();
                event
            } else {
                self.discover(&root, &mut publisher, progress)?
            };
            let done = publisher.finish(found, &self.cancel)?;
            self.trigger(|t| {
                t.root_scans += 1;
                t.walked_dirs += done.counters.dirs;
            });
            if done.outcome == ScanOutcome::Complete {
                index::set_rules(&self.db, &root.id, RULES)?;
            }
            progress(done.clone());
            events.push(done);
        }
        Ok(events)
    }
}

impl Catalog {
    /// Recheck one project and anything below it, without walking its whole
    /// root. Previous membership is never pruned here; the next full pass
    /// of the root reconciles removals.
    pub fn refresh_project(&self, id: &str, progress: &Progress<'_>) -> Res<ScanEvent> {
        self.trigger(|t| t.refreshes += 1);
        let _guard = self.writer()?;
        let summary = self.detail(id)?.project;
        let roots = self.visible_roots()?;
        let root = roots
            .iter()
            .filter(|r| {
                summary.roots.contains(&r.id) && summary.candidate.path.starts_with(&r.path)
            })
            .max_by_key(|r| r.path.as_os_str().len())
            .ok_or("Project root unavailable")?;
        if checked_directory(&root.path).as_ref() != Ok(&root.id) || root.single {
            return Err("Project root unavailable".into());
        }
        let started = index::now();
        let scope = Root {
            path: summary.candidate.path.clone(),
            ..root.clone()
        };
        let found = if summary.candidate.kind == DiscoveryKind::Folder {
            // Folder markers depend on depth below the root: recheck only
            // the folder itself and leave its subtree to the next full pass.
            let mut batch = Batch::default();
            batch.event.outcome = ScanOutcome::Complete;
            if checked_directory(&scope.path).as_deref() == Ok(id) {
                batch.projects.push(summary.candidate.clone());
            }
            batch
        } else {
            discovery::scan(
                &scope,
                std::slice::from_ref(&self.home),
                &self.cancel,
                &|_| {},
            )
        };
        let mut publisher = index::Publisher::begin(&self.db, root, false, started)?;
        publisher.add(&found.projects, &self.cancel)?;
        let mut event = found.event;
        self.trigger(|t| t.walked_dirs += event.counters.dirs);
        event.root = root.id.clone();
        event.started = started;
        event.counters.readmes += publisher.counters().readmes;
        event.counters.bytes += publisher.counters().bytes;
        progress(event.clone());
        Ok(event)
    }
}

impl Catalog {
    /// Walk one root and publish projects in small batches while the walk
    /// continues, so the list fills in during a first scan.
    fn discover(
        &self,
        root: &Root,
        publisher: &mut index::Publisher,
        progress: &Progress<'_>,
    ) -> Res<ScanEvent> {
        use std::sync::mpsc;
        let (send, receive) = mpsc::channel::<Vec<Candidate>>();
        let send = std::sync::Mutex::new(send);
        let last = std::sync::Mutex::new(ScanEvent::default());
        std::thread::scope(|threads| {
            let walk = threads.spawn(|| {
                let batch = discovery::scan_streaming(
                    root,
                    std::slice::from_ref(&self.home),
                    &self.cancel,
                    &|e| {
                        if let Ok(mut last) = last.lock() {
                            *last = e.clone();
                        }
                    },
                    &|found| {
                        if let Ok(send) = send.lock() {
                            let _ = send.send(found.to_vec());
                        }
                    },
                );
                batch
            });
            let tick = std::time::Duration::from_millis(250);
            let mut pending = Vec::new();
            let mut flushed = std::time::Instant::now();
            let report = |publisher: &index::Publisher| {
                let mut e = last.lock().map(|e| e.clone()).unwrap_or_default();
                e.root = root.id.clone();
                e.outcome = ScanOutcome::Scanning;
                e.counters.projects = publisher.published();
                progress(e);
            };
            loop {
                match receive.recv_timeout(tick) {
                    Ok(items) => pending.extend(items),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if walk.is_finished() {
                    pending.extend(receive.try_iter().flatten());
                    break;
                }
                if !pending.is_empty() && (pending.len() >= 64 || flushed.elapsed() >= tick) {
                    publisher.add(&std::mem::take(&mut pending), &self.cancel)?;
                    flushed = std::time::Instant::now();
                    report(publisher);
                } else if flushed.elapsed() >= tick {
                    flushed = std::time::Instant::now();
                    report(publisher);
                }
            }
            let batch = walk.join().map_err(|_| "Scan worker failed".to_string())?;
            pending.extend(receive.try_iter().flatten());
            publisher.add(&pending, &self.cancel)?;
            publisher.set_walked(batch.walked);
            Ok(batch.event)
        })
    }
}

mod observations;
mod potential;

/// Version of the discovery and document rules. Raise it when a change
/// means existing roots must be scanned again: 2 skips generated package
/// folders (Unity Library, PackageCache, environments) and recognizes
/// license texts; 3 stops listing dot folders and folders inside folder
/// projects; 4 stops listing skill folders and any folder below a folder
/// project, including a selected location that is itself one. Version 5
/// also suppresses folder projects inside tool and skill directories.
pub const RULES: i64 = 5;

/// What `Catalog::catch_up` found when the app started.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct CatchUp {
    /// Roots scanned again because a folder in them changed, a project went
    /// missing or no complete pass was saved.
    pub rescanned: Vec<RootId>,
    /// Projects whose files changed while the app was closed; rechecked.
    pub changed: Vec<CheckoutId>,
    /// Projects checked and found unchanged.
    pub unchanged: u64,
    /// Projects awaiting their first background measurement.
    pub unstamped: u64,
    /// Wall-clock milliseconds per stage, rounded down independently.
    pub load_ms: u64,
    pub roots_ms: u64,
    pub scan_ms: u64,
    pub stamps_ms: u64,
    pub compare_ms: u64,
    pub refresh_ms: u64,
    /// Roots scanned under older discovery or license rules.
    pub outdated: Vec<RootId>,
    pub ms: u64,
}

/// Discovery stops at an ordinary Git checkout with no nested search or
/// submodules. In that case there are legitimately no walked parent folders.
/// Require the previously indexed Git directory identity, not just its name.
fn sole_checkout(root: &Root, rows: &[ProjectSummary]) -> bool {
    if root.nested {
        return false;
    }
    let mut members = rows.iter().filter(|r| r.roots.contains(&root.id));
    let Some(row) = members.next() else {
        return false;
    };
    let c = &row.candidate;
    if row.stale
        || members.next().is_some()
        || c.id != root.id
        || c.path != root.path
        || c.kind != DiscoveryKind::Git
        || c.parent.is_some()
    {
        return false;
    }
    let git = root.path.join(".git");
    let absent = |path: PathBuf| {
        fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    checked_directory(&git).is_ok_and(|id| c.group.as_ref() == Some(&id))
        && absent(root.path.join(".gitmodules"))
        && absent(git.join("commondir"))
        && fs::symlink_metadata(git.join("HEAD")).is_ok_and(|m| m.is_file() && !linked(&m))
        && ["objects", "refs"].iter().all(|part| {
            fs::symlink_metadata(git.join(part)).is_ok_and(|m| m.is_dir() && !linked(&m))
        })
}

impl Catalog {
    /// At startup, find what changed while the app was closed and update
    /// only that. A root is scanned again only when one of the folders its
    /// last complete pass listed changed (a project added, removed or
    /// renamed) or one of its projects is gone. Every other project is
    /// compared with its saved stamp from directory listings; changed ones
    /// are rechecked, the rest keep their saved details, checks and sizes.
    /// Projects at or below `path` that are gone from disk (moved or deleted
    /// outside the app) leave the catalog without a scan of their root.
    /// Returns how many left.
    pub fn remove_missing_below(&self, path: &Path) -> Res<usize> {
        let _guard = self.writer()?;
        let gone: Vec<String> = self
            .search(Query::default())?
            .into_iter()
            .filter(|r| {
                r.candidate.path.starts_with(path)
                    && checked_directory(&r.candidate.path).as_ref() != Ok(&r.candidate.id)
            })
            .map(|r| r.candidate.id)
            .collect();
        if !gone.is_empty() {
            index::remove_projects(&self.db, &gone)?;
        }
        if let Some(parent) = path.parent() {
            index::touch_walked(
                &self.db,
                &parent.to_string_lossy(),
                discovery::modified_ms(parent),
            )?;
        }
        Ok(gone.len())
    }

    /// Startup: bring the catalog up to date with what changed while the
    /// app was closed. Roots last scanned under older discovery or license
    /// rules are scanned again once, which also drops entries those rules
    /// no longer list (such as packages inside Unity's PackageCache).
    /// Projects still pending from the previous session are included in
    /// `changed` once and their marks cleared.
    pub fn catch_up(&self, progress: &Progress<'_>) -> Res<CatchUp> {
        let clock = std::time::Instant::now();
        let through = self.pass_time()?;
        let pending = self.pending()?;
        let (mut report, _) = self.compare(progress, &[], &Default::default())?;
        let stage = std::time::Instant::now();
        let mut refresh = report.changed.clone();
        refresh.extend(
            pending
                .iter()
                .filter(|p| p.reason == "metadata")
                .map(|p| p.id.clone()),
        );
        refresh.sort();
        refresh.dedup();
        for id in &refresh {
            // README, license and Git details; ignore a project that
            // vanished meanwhile, the next pass of its root reconciles it.
            let _ = self.refresh_project(id, &|_| {});
        }
        for p in &pending {
            if !report.changed.contains(&p.id) {
                report.changed.push(p.id.clone());
            }
        }
        self.changed(report.changed.iter().cloned());
        let ids: Vec<String> = pending.into_iter().map(|p| p.id).collect();
        index::pending_clear(&self.db, &ids, through)?;
        report.refresh_ms = stage.elapsed().as_millis() as u64;
        report.ms = clock.elapsed().as_millis() as u64;
        Ok(report)
    }

    /// The time a pass starts, for clearing the marks it handles. A mark
    /// made later, even within the same millisecond, stays pending.
    pub(crate) fn pass_time(&self) -> Res<i64> {
        let through = index::pending_add(&self.db, &[], "")?;
        std::thread::sleep(std::time::Duration::from_millis(2));
        Ok(through)
    }

    /// The cheap check of the scheduled pass while the watcher runs: compare
    /// walked folders and project stamps with the saved ones, from
    /// listings only. A root is scanned again only when one of its folders
    /// moved, a project is gone, or it is listed in `extra` (changes outside
    /// projects the watcher deferred). Projects already pending or reported
    /// are not compared. A change found here was not reported by the
    /// watcher: review evidence is forgotten (a gap) and the project is
    /// marked pending for a metadata recheck. Returns the projects marked.
    pub(crate) fn reconcile(
        &self,
        progress: &Progress<'_>,
        extra: &[RootId],
    ) -> Res<Vec<CheckoutId>> {
        let mut skip: std::collections::HashSet<String> =
            self.pending()?.into_iter().map(|p| p.id).collect();
        skip.extend(self.reported());
        let (report, moved) = self.compare(progress, extra, &skip)?;
        self.trigger(|t| t.scans_reconcile += report.rescanned.len() as u64);
        if !report.changed.is_empty() || !moved.is_empty() {
            self.trigger(|t| t.unreported += (report.changed.len() + moved.len()) as u64);
            self.dirty.gap();
        }
        if !report.changed.is_empty() {
            self.mark_pending(&report.changed, "metadata")?;
        }
        Ok(report.changed)
    }

    /// Find roots and projects that changed since their saved state: rescan
    /// those roots, compare every other listed project's stamp (except
    /// `skip`). Returns the report (without refresh) and the roots whose
    /// walked folders moved although `extra` did not name them.
    fn compare(
        &self,
        progress: &Progress<'_>,
        extra: &[RootId],
        skip: &std::collections::HashSet<String>,
    ) -> Res<(CatchUp, Vec<RootId>)> {
        let clock = std::time::Instant::now();
        locations::refresh();
        let roots = self.visible_roots()?;
        let states = index::states(&self.db, &roots)?;
        let mut rows = index::search(&self.db, &Query::default())?;
        rows.retain_mut(|p| Self::visible(p, &roots));
        let mut report = CatchUp {
            load_ms: clock.elapsed().as_millis() as u64,
            ..CatchUp::default()
        };
        let mut unexpected = vec![];
        let stage = std::time::Instant::now();
        for root in &roots {
            let last = states.iter().find(|s| s.root.id == root.id);
            let complete = last.is_some_and(|s| s.last.outcome == ScanOutcome::Complete);
            let gone = rows.iter().any(|r| {
                r.roots.contains(&root.id)
                    && checked_directory(&r.candidate.path).as_ref() != Ok(&r.candidate.id)
            });
            let moved = if root.single {
                false
            } else {
                match index::walked(&self.db, &root.id)? {
                    None => gone || !complete || !sole_checkout(root, &rows),
                    Some(list) => list
                        .iter()
                        .any(|(p, ms)| discovery::modified_ms(Path::new(p)) != *ms),
                }
            };
            let outdated = index::rules(&self.db, &root.id)? < RULES;
            if outdated {
                report.outdated.push(root.id.clone());
            }
            if moved && complete && !outdated && !extra.contains(&root.id) {
                unexpected.push(root.id.clone());
            }
            if outdated
                || !complete
                || gone
                || moved
                || extra.contains(&root.id)
                || checked_directory(&root.path).as_ref() != Ok(&root.id)
            {
                report.rescanned.push(root.id.clone());
            }
        }
        report.roots_ms = stage.elapsed().as_millis() as u64;
        let stage = std::time::Instant::now();
        for id in &report.rescanned {
            self.scan(Some(id.clone()), false, progress)?;
        }
        if !report.rescanned.is_empty() {
            rows = self.search(Query::default())?;
        }
        report.scan_ms = stage.elapsed().as_millis() as u64;
        let stage = std::time::Instant::now();
        // One bulk read before starting workers. Projects with no saved
        // analysis belong to the initial measurement pass, not the
        // comparison. Projects of a rescanned root are compared too: a scan
        // rereads catalog details but measures nothing.
        let saved = index::cache_stamps(&self.db)?;
        let mut todo = Vec::new();
        for row in rows {
            if row.stale || skip.contains(&row.candidate.id) {
                continue;
            }
            if let Some(stamps) = saved.get(&row.candidate.id) {
                todo.push((row.candidate, stamps));
            } else {
                report.unstamped += 1;
            }
        }
        report.stamps_ms = stage.elapsed().as_millis() as u64;
        let stage = std::time::Instant::now();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let changed = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|threads| {
            for _ in 0..todo.len().min(8) {
                threads.spawn(|| loop {
                    self.yield_to_foreground();
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((candidate, stamps)) = todo.get(i) else {
                        break;
                    };
                    if self.changed_since_saved(candidate, stamps) {
                        if let Ok(mut c) = changed.lock() {
                            c.push(candidate.id.clone());
                        }
                    }
                });
            }
        });
        report.changed = changed.into_inner().unwrap_or_default();
        report.changed.sort();
        report.unchanged = (todo.len() - report.changed.len()) as u64;
        report.compare_ms = stage.elapsed().as_millis() as u64;
        report.ms = clock.elapsed().as_millis() as u64;
        Ok((report, unexpected))
    }
}
