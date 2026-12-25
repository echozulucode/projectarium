use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Member {
    pub path: String,
    pub directory: bool,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub version: u32,
    pub id: String,
    pub files: Vec<Member>,
    pub excluded: Vec<String>,
    pub git: Option<String>,
}
use crate::evidence::now;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io::{Read, Seek},
    sync::Mutex,
};
use uuid::Uuid;

#[derive(Debug, Serialize, Clone)]
pub struct ArchivePlan {
    pub id: String,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub expires: i64,
    pub files: Vec<Member>,
    pub optional: Vec<String>,
    pub git: Option<String>,
    /// Secret files (`.env`, keys, credentials) left out of every archive.
    /// They stay in the project folder.
    pub secrets: Vec<String>,
}

/// Files that hold secrets and never go into an archive: environment files
/// (but not `.env.example` and similar templates), private keys and
/// certificates, and credential stores.
pub fn secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let template = ["example", "sample", "template", "dist", "defaults"]
        .iter()
        .any(|t| name.ends_with(&format!(".{t}")));
    (name == ".env" || name.starts_with(".env.") || name.ends_with(".env")) && !template
        || name.starts_with("id_rsa")
        || name.starts_with("id_ecdsa")
        || name.starts_with("id_ed25519")
        || matches!(
            name.as_str(),
            ".npmrc"
                | ".pypirc"
                | ".netrc"
                | "_netrc"
                | ".git-credentials"
                | "credentials"
                | "credentials.json"
                | "secrets.json"
                | "secrets.yaml"
                | "secrets.yml"
                | "service-account.json"
                | ".dockercfg"
        )
        || matches!(
            name.rsplit_once('.').map(|(_, e)| e),
            Some(
                "pem" | "key" | "pfx" | "p12" | "ppk" | "jks" | "keystore" | "kdbx" | "asc" | "gpg"
            )
        )
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveReceipt {
    #[serde(default)]
    pub bundle_id: Option<String>,
    pub id: String,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub sha256: String,
    pub bytes: u64,
    pub finished: i64,
    pub excluded: Vec<String>,
    pub restored: Vec<PathBuf>,
}
pub use crate::source::Omission;

/// What an archive would hold and leave out (`archive_preview`).
#[derive(Debug, Serialize, Clone)]
pub struct ArchivePreview {
    pub source: PathBuf,
    /// The archive folder the ZIP goes into.
    pub destination: PathBuf,
    pub files: usize,
    pub bytes: u64,
    /// Left out whatever is chosen: Git data, packages, caches, build
    /// output, and anything that cannot be packed.
    pub omitted: Vec<Omission>,
    /// Ignored files (logs, data) left out only by Deep clean.
    pub ignored: usize,
    pub ignored_bytes: u64,
    /// Private files (`.env`, keys): never in the ZIP; kept beside it when
    /// the folder is deleted.
    pub secrets: Vec<String>,
    /// Git history that exists only in this folder.
    pub history: Option<String>,
    /// The folder can be deleted after archiving.
    pub removable: bool,
}

struct Smart {
    c: Candidate,
    members: Vec<Member>,
    omitted: Vec<Omission>,
    generated: BTreeSet<String>,
    tracked: BTreeSet<String>,
    ignored: Vec<String>,
    secrets: Vec<String>,
    history: Option<String>,
}
impl Smart {
    fn removable(&self) -> bool {
        self.c.parent.is_none()
            && matches!(self.c.kind, DiscoveryKind::Git | DiscoveryKind::Folder)
            && !self.omitted.iter().any(|o| o.keep)
    }
}

/// Commits on local branches that no remote has, and stashes: history the
/// ZIP does not hold.
fn local_history(root: &Path) -> Option<String> {
    let count = |args: &[&str]| -> Option<usize> {
        let out = discovery::plumbing(root, args, None).ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().parse().ok())
            .flatten()
    };
    let has_head = discovery::plumbing(root, &["rev-parse", "--verify", "--quiet", "HEAD"], None)
        .is_ok_and(|o| o.status.success());
    if !has_head {
        return None;
    }
    // HEAD too: commits made on a detached HEAD are on no branch.
    let commits = count(&[
        "rev-list",
        "--count",
        "HEAD",
        "--branches",
        "--not",
        "--remotes",
    ]);
    let stashes = discovery::plumbing(
        root,
        &["for-each-ref", "--format=%(objectname) %(refname)"],
        None,
    )
    .ok()
    .filter(|o| o.status.success())
    .map(|o| {
        usize::from(
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.ends_with(" refs/stash")),
        )
    });
    match (commits, stashes) {
        (Some(0), Some(0)) => None,
        (None, _) | (_, None) => {
            Some("Git history could not be checked; it is not in the ZIP.".into())
        }
        (Some(c), Some(st)) => {
            let mut parts = vec![];
            if c > 0 {
                parts.push(format!(
                    "{c} commit{} not pushed to any remote",
                    if c == 1 { "" } else { "s" }
                ));
            }
            if st > 0 {
                parts.push("stashed changes".to_string());
            }
            Some(format!(
                "{} exist only in this folder; the ZIP holds the files, not the history. Push first to keep them.",
                parts.join(" and ")
            ))
        }
    }
}

/// What `archive_project` did.
#[derive(Debug, Serialize)]
pub struct ArchiveOutcome {
    pub receipt: ArchiveReceipt,
    /// The cleanup run before packing, when one was asked for and offered
    /// anything.
    pub cleaned: Option<ActionReceipt>,
    /// The project folder was deleted.
    pub removed: bool,
    /// Set aside but not fully deleted: what remains, to delete by hand.
    pub left: Option<PathBuf>,
    /// Deletion was asked for but the folder was kept, and why.
    pub kept: Option<String>,
    /// What the ZIP leaves out, and why.
    pub omitted: Vec<Omission>,
    /// Where private files were saved beside the ZIP.
    pub private: Option<PathBuf>,
    /// The folder was in use; `archive_delete` can try again.
    #[serde(default)]
    pub in_use: bool,
}
#[derive(Serialize)]
pub struct ArchiveHistory {
    pub receipts: Vec<ArchiveReceipt>,
    pub incomplete: Vec<PathBuf>,
}
#[derive(Default)]
pub(super) struct Session {
    cancel: AtomicBool,
    draft: Mutex<Option<Draft>>,
}
struct Draft {
    checkout: CheckoutId,
    plan: ArchivePlan,
    // Bind the review to the directory seen at planning time, including absence.
    storage: Option<String>,
}

// An inaccessible path or even a dangling reparse point is never "missing".
fn present(path: &Path) -> Res<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(err(e)),
    }
}

fn uuid() -> String {
    Uuid::new_v4().to_string()
}
fn valid_id(s: &str) -> bool {
    Uuid::parse_str(s).is_ok_and(|u| u.to_string() == s)
}
pub(super) fn digest(file: &mut File, tick: &dyn Fn() -> Res<()>) -> Res<String> {
    file.rewind().map_err(err)?;
    let mut hash = Sha256::new();
    let mut chunk = vec![0; 256 * 1024];
    loop {
        tick()?;
        let n = file.read(&mut chunk).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
    }
    file.rewind().map_err(err)?;
    Ok(format!("{:x}", hash.finalize()))
}
pub(super) fn save(path: &Path, data: &impl Serialize) -> Res<()> {
    let mut file = File::create_new(path).map_err(err)?;
    serde_json::to_writer(&mut file, data).map_err(err)?;
    file.sync_all().map_err(err)
}
/// The ZIP's file name, `YYYYMMDD-<project>.zip` (owner's choice): the local
/// date and the project's folder name, so a
/// ZIP moved out to long-term storage still says what it holds (PA-I72).
/// Characters Windows does not allow become `-`; reserved names and empty
/// names get a safe stand-in.
pub fn zip_name(project: &Path, date: &str) -> String {
    let raw = project
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut name: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    name = name.trim().trim_end_matches(['.', ' ']).to_string();
    if name.chars().count() > 80 {
        name = name
            .chars()
            .take(80)
            .collect::<String>()
            .trim_end_matches(['.', ' '])
            .to_string();
    }
    let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && base.as_bytes()[3].is_ascii_digit());
    if name.is_empty() || name.starts_with('.') && name.trim_start_matches('.').is_empty() {
        name = "project".into();
    } else if reserved {
        name.push_str("-project");
    }
    format!("{date}-{name}.zip")
}

/// Today's local date, `YYYYMMDD`.
pub(crate) fn local_date() -> String {
    local_date_at(now().unwrap_or(0))
}

/// The local date of a Unix time, `YYYYMMDD`: the day an archive was made.
pub(crate) fn local_date_at(secs: i64) -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::{FILETIME, SYSTEMTIME},
            System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
        };
        let ticks = (secs.max(0) as u64 + 11_644_473_600) * 10_000_000;
        let ft = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        // SAFETY: both calls only fill the plain structs they are given.
        let local = unsafe {
            let mut utc: SYSTEMTIME = std::mem::zeroed();
            let mut local: SYSTEMTIME = std::mem::zeroed();
            (FileTimeToSystemTime(&ft, &mut utc) != 0
                && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0)
                .then_some(local)
        };
        if let Some(t) = local {
            return format!("{:04}{:02}{:02}", t.wYear, t.wMonth, t.wDay);
        }
    }
    let days = secs.div_euclid(86_400);
    // Civil date from days since 1970-01-01 (UTC).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}{m:02}{d:02}")
}

/// The ZIP's file name inside its bundle, from the receipt: `project.zip`
/// for archives made before PA-I72, `YYYYMMDD-<project>.zip` after.
pub(crate) fn zip_in(base: &Path, r: &ArchiveReceipt) -> Res<String> {
    let name = r
        .destination
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| {
            n.to_ascii_lowercase().ends_with(".zip")
                && !n.contains(['/', '\\', ':'])
                && r.destination.parent() == Some(base)
        })
        .ok_or("Archive location changed")?;
    Ok(name.to_string())
}

pub(super) fn load<T: serde::de::DeserializeOwned>(base: &Path, name: &str) -> Res<T> {
    let f = source::open_file(base, name)?;
    if f.metadata().map_err(err)?.len() > 64 * 1024 * 1024 {
        return Err("Oversized archive record".into());
    }
    serde_json::from_reader(std::io::BufReader::new(f)).map_err(err)
}

// Windows MoveFileW without MOVEFILE_REPLACE_EXISTING or a copy fallback.
// The entire verified bundle, including its receipt, appears in one rename.
#[cfg(windows)]
fn publish(stage: tempfile::TempDir, dest: &Path) -> Res<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let from = wide(stage.path());
    let to = wide(dest);
    // SAFETY: terminated native paths live through the non-replacing move.
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(from.as_ptr(), to.as_ptr()) }
        == 0
    {
        return Err(err(std::io::Error::last_os_error()));
    }
    let _ = stage.keep();
    Ok(())
}
#[cfg(not(windows))]
fn publish(_: tempfile::TempDir, _: &Path) -> Res<()> {
    Err("Requires Windows NTFS".into())
}

/// Move a project folder in one step. A scan, indexer or antivirus may hold
/// it for a moment, so wait up to about ten seconds before giving up.
fn move_patiently(from: &Path, to: &Path, id: &str) -> Res<()> {
    let mut moved = quarantine::move_checkout(from, to, id, &|| Ok(()));
    for wait in [250, 500, 1000, 1500, 2000, 2500, 2500] {
        if moved.is_ok() || !from.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(wait));
        moved = quarantine::move_checkout(from, to, id, &|| Ok(()));
    }
    moved
}

fn verify_tree(root: &Path, manifest: &Manifest, tick: &dyn Fn() -> Res<()>) -> Res<()> {
    let (files, git) = source::inspect_tree(root, manifest.git.is_some(), tick, true)?;
    // An omitted secret that Git sees as untracked changes the status
    // summary; every file, `.git` included, is still compared.
    let secrets_left_out = manifest.excluded.iter().any(|p| secret(p));
    if files != manifest.files || (git != manifest.git && !secrets_left_out) {
        return Err("Extracted contents or Git state differ from review".into());
    }
    Ok(())
}

type Snapshot = (Candidate, Vec<Member>, Option<String>, Vec<String>);
impl Catalog {
    fn begin_archive(&self) -> Res<impl Sized> {
        let home = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let guard = self.patient_writer(30)?;
        self.preservation.cancel.store(false, Ordering::Release);
        Ok((home, guard))
    }
    pub fn cancel_archive(&self) {
        self.preservation.cancel.store(true, Ordering::Release)
    }
    fn checkpoint(&self) -> Res<()> {
        if self.preservation.cancel.load(Ordering::Acquire) {
            Err("Canceled. No output published.".into())
        } else {
            Ok(())
        }
    }
    /// `YYYYMMDD-<project>.zip`, with `-2`, `-3`… when another archive in the
    /// archive folder already uses that name, so ZIPs moved out together
    /// never collide.
    fn unique_zip_name(&self, project: &Path, date: &str) -> String {
        let first = zip_name(project, date);
        let location = self.archive_location();
        let taken = |name: &str| {
            location.join(name).exists()
                || fs::read_dir(&location).is_ok_and(|items| {
                    items.flatten().any(|e| {
                        e.file_name().to_string_lossy().starts_with("archive-")
                            && e.path().join(name).exists()
                    })
                })
        };
        if !taken(&first) {
            return first;
        }
        let stem = first.trim_end_matches(".zip");
        (2..)
            .map(|n| format!("{stem}-{n}.zip"))
            .find(|n| !taken(n))
            .unwrap_or(first)
    }
    pub fn archive_location(&self) -> PathBuf {
        self.home.join("Archives")
    }

    // Caller keeps the catalog home pinned. Never create directories when
    // looking up a receipt, listing history or preparing a review.
    fn archive_storage(&self) -> Res<Option<impl Sized>> {
        let path = self.archive_location();
        if !present(&path)? {
            return Ok(None);
        }
        let pin = quarantine::lock_directory(&path)?;
        checked_directory(&path)?;
        if plain_path(&path)? != path {
            return Err("Archive storage changed".into());
        }
        Ok(Some(pin))
    }

    // A legacy bundle remains at its original path. Never resolve ambiguity by
    // silently preferring the other location, even when one copy is invalid.
    fn existing_bundle(&self, id: &str) -> Res<PathBuf> {
        if !valid_id(id) {
            return Err("Invalid archive ID".into());
        }
        let storage = self.archive_storage()?;
        let name = format!("archive-{id}");
        let current = self.archive_location().join(&name);
        let legacy = self.home.join(name);
        match (storage.is_some() && present(&current)?, present(&legacy)?) {
            (true, false) => Ok(current),
            (false, true) => Ok(legacy),
            (true, true) => Err("Duplicate archive ID in current and legacy storage".into()),
            (false, false) => Err("Archive unavailable".into()),
        }
    }
    pub(super) fn snapshot(&self, id: &str) -> Res<Snapshot> {
        locations::refresh();
        let c = self.detail(id)?.project.candidate;
        self.live(&c)?;
        if locations::inventory_only(&c.path) {
            return Err("Sync-managed folder is inventory only".into());
        }
        if c.parent.is_some() || !matches!(c.kind, DiscoveryKind::Git | DiscoveryKind::Folder) {
            return Err(
                "Only standalone folders or independent Git repositories can be archived".into(),
            );
        }
        let git = c.kind == DiscoveryKind::Git;
        let (files, state) = source::inspect(&c.path, git, &|| self.checkpoint())?;
        let mut optional = Vec::new();
        if git && c.commit.is_some() {
            let mode = PreviewMode::Artifacts;
            let preview = self.preview(vec![id.into()], mode)?;
            if let Some(report) = preview.projects.first() {
                // The Git status fingerprint must also survive removal of each optional path.
                let mut eligible = self.choices(report, mode).unwrap_or_default();
                // Whole dependency and build folders (node_modules, target,
                // environments): every file below one may be left out.
                let units: Vec<String> = report
                    .inspection
                    .items
                    .iter()
                    .filter(|i| i.group == "environment" && i.decision == "review")
                    .map(|i| format!("{}/", i.path))
                    .collect();
                if !units.is_empty() {
                    eligible.extend(
                        files
                            .iter()
                            .filter(|m| !m.directory)
                            .map(|m| m.path.clone())
                            .filter(|p| units.iter().any(|u| p.starts_with(u.as_str()))),
                    );
                    eligible.sort();
                    eligible.dedup();
                }
                if !eligible.is_empty() {
                    let others = discovery::plumbing(
                        &c.path,
                        &["ls-files", "--others", "--exclude-standard", "-z"],
                        None,
                    )?;
                    if others.status.success() && others.stderr.is_empty() {
                        let visible = others.stdout.split(|&b| b == 0).collect::<BTreeSet<_>>();
                        optional = eligible
                            .into_iter()
                            .filter(|p| !visible.contains(p.as_bytes()))
                            .collect();
                    }
                }
            }
        }
        self.live(&c)?;
        self.checkpoint()?;
        Ok((c, files, state, optional))
    }
    pub fn archive_plan(&self, checkout: &str, progress: &dyn Fn(&str)) -> Res<ArchivePlan> {
        let _guard = self.begin_archive()?;
        let mut slot = self
            .preservation
            .draft
            .lock()
            .map_err(|_| "Review unavailable")?;
        *slot = None;
        progress("Reading files and verifying project boundaries");
        let (c, files, git, optional) = self.snapshot(checkout)?;
        let storage = self
            .archive_storage()?
            .map(|_pin| checked_directory(&self.archive_location()))
            .transpose()?;
        let id = uuid();
        let secrets = files
            .iter()
            .filter(|m| !m.directory && secret(&m.path))
            .map(|m| m.path.clone())
            .collect();
        let plan = ArchivePlan {
            destination: self
                .archive_location()
                .join(format!("archive-{id}"))
                .join(self.unique_zip_name(&c.path, &local_date())),
            id,
            source: c.path,
            files,
            secrets,
            git,
            optional,
            expires: now()? + 300,
        };
        *slot = Some(Draft {
            checkout: checkout.into(),
            plan: plan.clone(),
            storage,
        });
        Ok(plan)
    }
    fn revalidate_archive(&self, checkout: &str, plan: &ArchivePlan) -> Res<()> {
        let (c, files, git, optional) = self.snapshot(checkout)?;
        if c.path != plan.source
            || files != plan.files
            || git != plan.git
            || optional != plan.optional
        {
            return Err("Source changed. Review the project again.".into());
        }
        Ok(())
    }
    pub fn archive_apply(
        &self,
        id: &str,
        excluded: Vec<String>,
        progress: &dyn Fn(&str),
    ) -> Res<ArchiveReceipt> {
        let _guard = self.begin_archive()?;
        self.pack_reviewed(id, excluded, false, progress)
    }

    /// What an archive made with `archive_project` would hold and leave
    /// out, for the dialog. Nothing is written.
    pub fn archive_preview(&self, checkout: &str, progress: &dyn Fn(&str)) -> Res<ArchivePreview> {
        let _guard = self.begin_archive()?;
        progress("Reading files");
        let s = self.smart_snapshot(checkout)?;
        let size = |paths: &[String]| {
            s.members
                .iter()
                .filter(|m| paths.contains(&m.path))
                .map(|m| m.bytes)
                .sum::<u64>()
        };
        Ok(ArchivePreview {
            source: s.c.path.clone(),
            destination: self.archive_location(),
            files: s.members.iter().filter(|m| !m.directory).count(),
            bytes: s.members.iter().map(|m| m.bytes).sum(),
            ignored: s.ignored.len(),
            ignored_bytes: size(&s.ignored),
            secrets: s.secrets.clone(),
            history: s.history.clone(),
            removable: s.removable(),
            omitted: s.omitted,
        })
    }

    /// The owner's archive (PA-I72). `clean` chooses what is left out:
    /// Clean leaves out Git data, private files, installed packages,
    /// environments, caches and build output; Deep clean also leaves out
    /// files the project ignores, such as logs. Items that cannot be packed
    /// are left out and listed instead of failing. The ZIP is extracted and
    /// checked; with `remove` the project folder is then deleted, unless
    /// something in it was neither packed nor rebuildable. Private files
    /// are kept beside the ZIP (`private/`), never in it.
    ///
    /// Without `clean`, the exact copy: every file and Git history, as the
    /// review-based archive makes it.
    pub fn archive_project(
        &self,
        checkout: &str,
        clean: Option<PreviewMode>,
        remove: bool,
        progress: &dyn Fn(&str),
    ) -> Res<ArchiveOutcome> {
        let Some(mode) = clean else {
            return self.exact_archive(checkout, remove, progress);
        };
        let receipt;
        let s;
        {
            let _guard = self.begin_archive()?;
            progress("Reading files");
            s = self.smart_snapshot(checkout)?;
            let mut excluded: BTreeSet<String> = s.secrets.iter().cloned().collect();
            if mode == PreviewMode::Squeaky {
                excluded.extend(s.ignored.iter().cloned());
            }
            let id = uuid();
            let manifest = Manifest {
                version: 1,
                id: id.clone(),
                files: s
                    .members
                    .iter()
                    .filter(|m| !excluded.contains(&m.path))
                    .cloned()
                    .collect(),
                excluded: excluded.into_iter().collect(),
                git: None,
            };
            let storage = self
                .archive_storage()?
                .map(|_pin| checked_directory(&self.archive_location()))
                .transpose()?;
            let destination = self
                .archive_location()
                .join(format!("archive-{id}"))
                .join(self.unique_zip_name(&s.c.path, &local_date()));
            let recheck = || {
                let (members, _) =
                    source::archive_inventory(&s.c.path, &s.generated, &s.tracked, &|| {
                        self.checkpoint()
                    })?;
                if members != s.members {
                    return Err(
                        "Files changed while packing. Nothing was deleted; try again.".into(),
                    );
                }
                Ok(())
            };
            receipt = self.pack_into_storage(
                &s.c.path,
                &destination,
                manifest,
                storage,
                &recheck,
                progress,
            )?;
        }
        let mut outcome = ArchiveOutcome {
            receipt,
            cleaned: None,
            removed: false,
            left: None,
            kept: None,
            omitted: s.omitted.clone(),
            private: None,
            in_use: false,
        };
        if !remove {
            return Ok(outcome);
        }
        if !s.removable() {
            let items = s
                .omitted
                .iter()
                .filter(|o| o.keep)
                .take(5)
                .map(|o| format!("{} ({})", o.path, o.reason))
                .collect::<Vec<_>>()
                .join(", ");
            outcome.kept = Some(if items.is_empty() {
                "Only standalone projects are deleted after archiving.".into()
            } else {
                format!(
                    "The project folder was kept because these could not go into the ZIP: {items}"
                )
            });
            return Ok(outcome);
        }
        let bundle = outcome
            .receipt
            .destination
            .parent()
            .ok_or("Missing archive")?
            .to_path_buf();
        // Neither in the ZIP nor saved beside it: ignored files Deep clean
        // left out. They go to the Recycle Bin, as they do in Deep clean.
        let skipped: Vec<String> = outcome
            .receipt
            .excluded
            .iter()
            .filter(|p| !s.secrets.contains(p) && s.members.iter().any(|m| &m.path == *p))
            .cloned()
            .collect();
        self.save_private(&s, &bundle, &mut outcome, progress)?;
        progress("Deleting the project folder");
        self.delete_smart(&s, &skipped, &mut outcome)?;
        Ok(outcome)
    }

    fn delete_smart(&self, s: &Smart, skipped: &[String], outcome: &mut ArchiveOutcome) -> Res<()> {
        self.delete_archived(
            &s.c,
            &|p: &Path| {
                Ok(
                    source::archive_inventory(p, &s.generated, &s.tracked, &|| self.checkpoint())?
                        .0
                        == s.members,
                )
            },
            skipped,
            outcome,
        )
    }

    fn save_private(
        &self,
        s: &Smart,
        bundle: &Path,
        outcome: &mut ArchiveOutcome,
        progress: &dyn Fn(&str),
    ) -> Res<()> {
        if !s.secrets.is_empty() {
            progress("Saving private files beside the ZIP");
            let private = bundle.join("private");
            for path in &s.secrets {
                let target = private.join(path);
                if let Some(dir) = target.parent() {
                    fs::create_dir_all(dir).map_err(err)?;
                }
                fs::copy(s.c.path.join(path), &target).map_err(err)?;
                let saved = digest(&mut File::open(&target).map_err(err)?, &|| Ok(()))?;
                let original = s.members.iter().find(|m| &m.path == path);
                if original.is_none_or(|m| m.sha256 != saved) {
                    return Err(format!(
                        "Could not save {path} beside the ZIP. The project folder was kept."
                    ));
                }
            }
            outcome.private = Some(private);
        }
        Ok(())
    }

    /// Delete a project folder whose archive is already saved, after it was
    /// in use (PA-I72). The folder must still match what the ZIP holds.
    pub fn archive_delete(
        &self,
        checkout: &str,
        archive: &str,
        progress: &dyn Fn(&str),
    ) -> Res<ArchiveOutcome> {
        let mut incomplete = vec![];
        let receipt = self.receipt(archive, &mut incomplete)?;
        let bundle = receipt
            .destination
            .parent()
            .ok_or("Missing archive")?
            .to_path_buf();
        let manifest: Manifest = load(&bundle, "manifest.json")?;
        let mut outcome = ArchiveOutcome {
            receipt,
            cleaned: None,
            removed: false,
            left: None,
            kept: None,
            omitted: vec![],
            private: None,
            in_use: false,
        };
        progress("Checking the folder against the ZIP");
        let c = self.detail(checkout)?.project.candidate;
        if c.path != outcome.receipt.source {
            return Err("This archive was made from another folder.".into());
        }
        let changed = "The project changed since it was archived, so the folder was kept. Archive it again to include the changes.";
        if manifest.git.is_some() {
            if !manifest.excluded.is_empty()
                || source::inventory(&c.path, true, &|| self.checkpoint(), false)? != manifest.files
            {
                return Err(changed.into());
            }
            progress("Deleting the project folder");
            let files = manifest.files.clone();
            self.delete_archived(
                &c,
                &|p: &Path| Ok(source::inventory(p, true, &|| self.checkpoint(), false)? == files),
                &[],
                &mut outcome,
            )?;
            return Ok(outcome);
        }
        let s = self.smart_snapshot(checkout)?;
        let excluded: BTreeSet<&String> = manifest.excluded.iter().collect();
        let packed: Vec<Member> = s
            .members
            .iter()
            .filter(|m| !excluded.contains(&m.path))
            .cloned()
            .collect();
        if packed != manifest.files || !s.removable() {
            return Err(changed.into());
        }
        // Neither in the ZIP nor saved beside it: ignored files Deep clean
        // left out. They go to the Recycle Bin, as they do in Deep clean.
        let skipped: Vec<String> = outcome
            .receipt
            .excluded
            .iter()
            .filter(|p| !s.secrets.contains(p) && s.members.iter().any(|m| &m.path == *p))
            .cloned()
            .collect();
        self.save_private(&s, &bundle, &mut outcome, progress)?;
        progress("Deleting the project folder");
        self.delete_smart(&s, &skipped, &mut outcome)?;
        Ok(outcome)
    }

    /// Move the project folder aside in one step, compare it with what was
    /// packed, then delete it; anything different is moved back. `skipped`
    /// names files left out of the ZIP that no tool recreates: they go to
    /// the Recycle Bin first, and the folder is kept when they cannot.
    fn delete_archived(
        &self,
        c: &Candidate,
        same: &dyn Fn(&Path) -> Res<bool>,
        skipped: &[String],
        outcome: &mut ArchiveOutcome,
    ) -> Res<()> {
        let source = c.path.clone();
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Missing project name")?;
        let parent = source.parent().ok_or("Missing project parent")?;
        let aside = parent.join(format!(".{name}.archived-{}", &outcome.receipt.id[..8]));
        fs::create_dir(&aside).map_err(err)?;
        let holding = aside.join(name);
        if let Err(e) = move_patiently(&source, &holding, &c.id) {
            let _ = fs::remove_dir(&aside);
            let users = crate::holders::holders(&source);
            outcome.in_use = true;
            outcome.kept = Some(if users.is_empty() {
                format!(
                    "The ZIP is saved. The project folder is open in another program, so it was not deleted ({e}). Close any editor, terminal or Explorer window in it, then press Delete folder."
                )
            } else {
                format!(
                    "The ZIP is saved. The project folder is open in {}, so it was not deleted. Close it there, then press Delete folder.",
                    users.join(", ")
                )
            });
            return Ok(());
        }
        if !same(&holding).unwrap_or(false) {
            move_patiently(&holding, &source, &c.id).map_err(|e| {
                format!(
                    "The project changed after packing and could not be put back ({e}). It is at {}. The ZIP was kept.",
                    holding.display()
                )
            })?;
            let _ = fs::remove_dir(&aside);
            outcome.kept = Some("The project changed while it was packed, so the folder was kept. Archive it again to include the changes.".into());
            return Ok(());
        }
        if let Err(e) = self.recycle_skipped(&aside, &holding, name, skipped) {
            move_patiently(&holding, &source, &c.id).map_err(|e| {
                format!(
                    "Files left out of the ZIP could not go to the Recycle Bin, and the project could not be put back ({e}). It is at {}. The ZIP was kept.",
                    aside.display()
                )
            })?;
            let _ = fs::remove_dir(&aside);
            outcome.kept = Some(format!(
                "The ZIP is saved, but the ignored files left out of it could not go to the Recycle Bin, so the project folder was kept ({e}). Archive it with Clean to put them in the ZIP."
            ));
            return Ok(());
        }
        match fs::remove_dir_all(&aside) {
            Ok(()) => outcome.removed = true,
            Err(_) => outcome.left = Some(aside),
        }
        let _ = self.remove_missing_below(&source);
        Ok(())
    }

    /// Gather `skipped` from the set-aside project into one folder, so the
    /// Recycle Bin shows a single item, and recycle it. On failure every
    /// file is back in `holding`.
    fn recycle_skipped(
        &self,
        aside: &Path,
        holding: &Path,
        name: &str,
        skipped: &[String],
    ) -> Res<()> {
        if skipped.is_empty() {
            return Ok(());
        }
        let bin = aside.join(format!("{name} (left out of the archive)"));
        let mut moved: Vec<&String> = Vec::new();
        let result = (|| {
            for path in skipped {
                let target = bin.join(path);
                fs::create_dir_all(target.parent().ok_or("Missing folder")?).map_err(err)?;
                fs::rename(holding.join(path), &target).map_err(err)?;
                moved.push(path);
            }
            self.send_to_bin(&bin).map(|_| ())
        })();
        if result.is_err() {
            for path in moved {
                fs::rename(bin.join(path), holding.join(path)).map_err(err)?;
            }
            fs::remove_dir_all(&bin).map_err(err)?;
        }
        result
    }

    /// The exact copy: every file and Git history, through the review.
    fn exact_archive(
        &self,
        checkout: &str,
        remove: bool,
        progress: &dyn Fn(&str),
    ) -> Res<ArchiveOutcome> {
        let plan = self.archive_plan(checkout, progress).map_err(|e| {
            format!("{e}. The exact copy needs every file and Git's data in a plain state; choose Clean or Deep clean to leave out what cannot be packed.")
        })?;
        let receipt = {
            let _guard = self.begin_archive()?;
            self.pack_reviewed(&plan.id, vec![], remove, progress)?
        };
        let mut outcome = ArchiveOutcome {
            receipt,
            cleaned: None,
            removed: false,
            left: None,
            kept: None,
            omitted: vec![],
            private: None,
            in_use: false,
        };
        if remove {
            progress("Deleting the project folder");
            let c = self.detail(checkout)?.project.candidate;
            let git = plan.git.is_some();
            self.delete_archived(
                &c,
                &|p: &Path| {
                    Ok(source::inventory(p, git, &|| self.checkpoint(), false)? == plan.files)
                },
                &[],
                &mut outcome,
            )?;
        }
        Ok(outcome)
    }

    fn smart_snapshot(&self, checkout: &str) -> Res<Smart> {
        locations::refresh();
        let c = self.detail(checkout)?.project.candidate;
        self.live(&c)?;
        if c.kind == DiscoveryKind::Bare {
            return Err("A bare repository has no working files to archive.".into());
        }
        if locations::inventory_only(&c.path) {
            return Err("This folder is managed by a sync service; archive it from there.".into());
        }
        let git = preview::git_dirs(&c.path).ok().flatten().is_some();
        let items = |mode: PreviewMode| {
            self.preview(vec![checkout.into()], mode)
                .ok()
                .and_then(|p| p.projects.into_iter().next())
                .map(|r| r.inspection.items)
                .unwrap_or_default()
        };
        let generated: BTreeSet<String> = items(PreviewMode::Artifacts)
            .into_iter()
            .filter(|i| {
                matches!(i.group.as_str(), "environment" | "artifact") && i.decision != "blocked"
            })
            .map(|i| i.path)
            .collect();
        let mut tracked = BTreeSet::new();
        let mut history = None;
        if git {
            if let Ok(out) = discovery::plumbing(&c.path, &["ls-files", "--stage", "-z"], None) {
                if out.status.success() {
                    tracked = out
                        .stdout
                        .split(|b| *b == 0)
                        .filter_map(|r| r.splitn(2, |b| *b == b'\t').nth(1))
                        .map(|p| String::from_utf8_lossy(p).into_owned())
                        .collect();
                }
            }
            history = local_history(&c.path);
        }
        let (members, omitted) =
            source::archive_inventory(&c.path, &generated, &tracked, &|| self.checkpoint())?;
        let secrets: Vec<String> = members
            .iter()
            .filter(|m| !m.directory && secret(&m.path))
            .map(|m| m.path.clone())
            .collect();
        let mut ignored = Vec::new();
        if git {
            let units: Vec<(String, bool)> = items(PreviewMode::Squeaky)
                .into_iter()
                .filter(|i| {
                    i.decision != "blocked"
                        && !matches!(i.group.as_str(), "environment" | "artifact")
                })
                .map(|i| (i.path, i.group == "ignored_folder"))
                .collect();
            ignored = members
                .iter()
                .filter(|m| !m.directory && !secret(&m.path) && !tracked.contains(&m.path))
                .filter(|m| {
                    units.iter().any(|(p, folder)| {
                        m.path == *p || (*folder && m.path.starts_with(&format!("{p}/")))
                    })
                })
                .map(|m| m.path.clone())
                .collect();
        }
        self.checkpoint()?;
        Ok(Smart {
            c,
            members,
            omitted,
            generated,
            tracked,
            ignored,
            secrets,
            history,
        })
    }

    fn pack_reviewed(
        &self,
        id: &str,
        excluded: Vec<String>,
        with_secrets: bool,
        progress: &dyn Fn(&str),
    ) -> Res<ArchiveReceipt> {
        let Draft {
            checkout,
            plan,
            storage,
        } = self
            .preservation
            .draft
            .lock()
            .map_err(|_| "Review unavailable")?
            .take()
            .filter(|draft| draft.plan.id == id)
            .ok_or("Review the archive first")?;
        if now()? >= plan.expires {
            return Err("Archive review expired".into());
        }
        let mut skip = excluded.iter().collect::<BTreeSet<_>>();
        if skip.len() != excluded.len() || excluded.iter().any(|p| !plan.optional.contains(p)) {
            return Err("Unapproved archive exclusion".into());
        }
        // Secrets stay out of a ZIP made beside the project, whatever was
        // chosen. When the folder is deleted they go in, or they are lost.
        let secrets: &[String] = if with_secrets { &[] } else { &plan.secrets };
        skip.extend(secrets.iter());
        let excluded: Vec<String> = excluded
            .iter()
            .chain(secrets.iter())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        progress("Rechecking source");
        self.revalidate_archive(&checkout, &plan)?;
        let manifest = Manifest {
            version: 1,
            id: id.into(),
            files: plan
                .files
                .iter()
                .filter(|m| !skip.contains(&m.path))
                .cloned()
                .collect(),
            excluded,
            git: plan.git.clone(),
        };
        self.pack_into_storage(
            &plan.source,
            &plan.destination,
            manifest,
            storage,
            &|| self.revalidate_archive(&checkout, &plan),
            progress,
        )
    }

    /// Pack `manifest` from `source` into a new bundle in archive storage,
    /// extract and check it, run `recheck` on the source, then publish.
    fn pack_into_storage(
        &self,
        source: &Path,
        destination: &Path,
        manifest: Manifest,
        storage: Option<String>,
        recheck: &dyn Fn() -> Res<()>,
        progress: &dyn Fn(&str),
    ) -> Res<ArchiveReceipt> {
        let id = manifest.id.as_str();
        let excluded = manifest.excluded.clone();
        let location = self.archive_location();
        if storage.is_none() {
            fs::create_dir(&location).map_err(err)?;
        }
        let _storage = self.archive_storage()?.ok_or("Missing archive storage")?;
        if let Some(expected) = storage {
            if checked_directory(&location)? != expected {
                return Err("Archive storage replaced. Review again.".into());
            }
        }
        let name = format!("archive-{id}");
        let out = location.join(&name);
        let zip_file = destination
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| n.ends_with(".zip") && destination.parent() == Some(out.as_path()))
            .ok_or("Invalid archive name")?
            .to_string();
        if present(&out)? || present(&self.home.join(&name))? {
            return Err("Archive already exists".into());
        }
        let stage = tempfile::Builder::new()
            .prefix("packing-")
            .tempdir_in(&location)
            .map_err(err)?;
        let tick = || self.checkpoint();
        let _stage_lock = quarantine::lock_directory(stage.path())?;
        let path = stage.path().join(&zip_file);
        let mut zip = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(err)?;
        progress("Packing ZIP");
        tick()?;
        codec::pack(source, &mut zip, &manifest, &tick)?;
        drop(zip);
        let mut zip = source::open_file(stage.path(), &zip_file)?;
        let sha256 = digest(&mut zip, &tick)?;
        let bytes = zip.metadata().map_err(err)?.len();
        progress("Extracting and verifying ZIP");
        {
            let scratch = tempfile::Builder::new()
                .prefix("verifying-")
                .tempdir_in(&location)
                .map_err(err)?;
            let _lock = quarantine::lock_directory(scratch.path())?;
            codec::extract(&mut zip, scratch.path(), &manifest, &tick)?;
            verify_tree(scratch.path(), &manifest, &tick)?;
            drop(_lock);
            scratch.close().map_err(err)?;
        }
        progress("Checking source after packing");
        recheck()?;
        let receipt = ArchiveReceipt {
            bundle_id: Some(checked_directory(stage.path())?),
            id: id.into(),
            source: source.to_path_buf(),
            destination: destination.to_path_buf(),
            sha256,
            bytes,
            finished: now()?,
            excluded,
            restored: vec![],
        };
        save(&stage.path().join("manifest.json"), &manifest)?;
        save(&stage.path().join("receipt.json"), &receipt)?;
        self.storage_check()?;
        if present(&self.home.join(name))? {
            return Err("Archive ID conflict".into());
        }
        tick()?;
        drop(zip);
        drop(_stage_lock);
        publish(stage, &out)?;
        Ok(receipt)
    }
    pub(super) fn receipt(&self, id: &str, incomplete: &mut Vec<PathBuf>) -> Res<ArchiveReceipt> {
        let base = self.existing_bundle(id)?;
        let _lock = quarantine::lock_directory(&base)?;
        let mut r: ArchiveReceipt = load(&base, "receipt.json")?;
        if r.id != id {
            return Err("Invalid archive receipt".into());
        }
        let zip = source::open_file(
            &base,
            &zip_in(&base, &r).map_err(|_| "Invalid archive receipt")?,
        )?;
        if zip.metadata().map_err(err)?.len() != r.bytes {
            return Err("Archive size changed".into());
        }
        source::open_file(&base, "manifest.json")?;
        r.restored.clear();
        for item in fs::read_dir(&base).map_err(err)? {
            let entry = item.map_err(err)?;
            if entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix("restore-"))
                .is_some_and(valid_id)
                && checked_directory(&entry.path()).is_ok()
            {
                r.restored.push(entry.path());
            } else if entry
                .file_name()
                .to_string_lossy()
                .starts_with("restoring-")
            {
                incomplete.push(entry.path());
            }
        }
        Ok(r)
    }
    pub fn archive_folder(&self, id: &str, sha256: &str) -> Res<PathBuf> {
        let _home = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let base = self.existing_bundle(id)?;
        let _bundle = quarantine::lock_directory(&base)?;
        let receipt = self.receipt(id, &mut vec![])?;
        let mut zip = source::open_file(&base, &zip_in(&base, &receipt)?)?;
        let actual = checked_directory(&base)?;
        if receipt
            .bundle_id
            .as_ref()
            .is_some_and(|saved| saved != &actual)
            || receipt.sha256 != sha256
            || digest(&mut zip, &|| Ok(()))? != sha256
            || self.existing_bundle(id)? != base
            || checked_directory(&base)? != actual
        {
            return Err("Archive changed. Reopen history and check the verified copy.".into());
        }
        Ok(base)
    }

    pub fn archives(&self) -> Res<Vec<ArchiveReceipt>> {
        Ok(self.archive_history()?.receipts)
    }
    pub fn archive_history(&self) -> Res<ArchiveHistory> {
        let mut incomplete = Vec::new();
        let _home = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let mut receipts = vec![];
        let storage = self.archive_storage()?;
        let location = self.archive_location();
        let roots = std::iter::once(&self.home).chain(storage.as_ref().map(|_| &location));
        for root in roots {
            for item in fs::read_dir(root).map_err(err)? {
                let entry = item.map_err(err)?;
                if let Some(id) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.strip_prefix("archive-"))
                    .filter(|s| valid_id(s))
                {
                    match self.receipt(id, &mut incomplete) {
                        Ok(r) if r.destination.parent() == Some(entry.path().as_path()) => {
                            receipts.push(r)
                        }
                        _ => incomplete.push(entry.path()),
                    }
                } else if ["packing-", "verifying-"]
                    .iter()
                    .any(|prefix| entry.file_name().to_string_lossy().starts_with(prefix))
                {
                    incomplete.push(entry.path());
                }
            }
        }
        receipts.sort_by_key(|r| std::cmp::Reverse(r.finished));
        Ok(ArchiveHistory {
            receipts,
            incomplete,
        })
    }
    /// Renames ZIPs made before PA-I72 from `project.zip` to
    /// `YYYYMMDD-<project>.zip`, dated the day each was archived, so they
    /// can be moved to long-term storage like new ones. Runs at startup; a
    /// bundle that cannot be renamed now keeps working under its old name
    /// and is tried again next time. Returns the renamed ZIPs.
    pub fn migrate_archive_names(&self) -> Res<Vec<PathBuf>> {
        let _home = quarantine::lock_directory(&self.home)?;
        self.storage_check()?;
        let _guard = self.patient_writer(30)?;
        let storage = self.archive_storage()?;
        let location = self.archive_location();
        let roots = std::iter::once(&self.home).chain(storage.as_ref().map(|_| &location));
        let mut renamed = vec![];
        for root in roots {
            for item in fs::read_dir(root).map_err(err)? {
                let entry = item.map_err(err)?;
                if let Some(id) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.strip_prefix("archive-"))
                    .filter(|s| valid_id(s))
                {
                    if let Ok(Some(zip)) = self.rename_bundle_zip(id) {
                        renamed.push(zip);
                    }
                }
            }
        }
        Ok(renamed)
    }

    // The receipt is replaced first, then the ZIP renamed. If the app stops
    // in between, the next run finds the receipt's name missing and
    // `project.zip` of the recorded size, and finishes the rename.
    fn rename_bundle_zip(&self, id: &str) -> Res<Option<PathBuf>> {
        let base = self.existing_bundle(id)?;
        let _lock = quarantine::lock_directory(&base)?;
        let r: ArchiveReceipt = load(&base, "receipt.json")?;
        if r.id != id {
            return Err("Invalid archive receipt".into());
        }
        let name = zip_in(&base, &r)?;
        let old = base.join("project.zip");
        let recorded = |p: &Path| {
            fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && !linked(&m) && m.len() == r.bytes)
        };
        let move_zip = |to: &Path| -> Res<()> {
            if present(to)? {
                return Err("Archive name taken".into());
            }
            fs::rename(&old, to).map_err(err)
        };
        if name != "project.zip" {
            let zip = base.join(&name);
            if !present(&zip)? && recorded(&old) {
                move_zip(&zip)?;
                return Ok(Some(zip));
            }
            return Ok(None);
        }
        if !recorded(&old) {
            return Err("Archive size changed".into());
        }
        let zip = base.join(self.unique_zip_name(&r.source, &local_date_at(r.finished)));
        let updated = ArchiveReceipt {
            destination: zip.clone(),
            ..r
        };
        let pending = base.join("receipt.json.renaming");
        if present(&pending)? {
            fs::remove_file(&pending).map_err(err)?;
        }
        save(&pending, &updated)?;
        fs::rename(&pending, base.join("receipt.json")).map_err(err)?;
        move_zip(&zip)?;
        Ok(Some(zip))
    }
    pub fn restore_archive(&self, id: &str, progress: &dyn Fn(&str)) -> Res<ArchiveReceipt> {
        let _guard = self.begin_archive()?;
        let base = self.existing_bundle(id)?;
        let _lock = quarantine::lock_directory(&base)?;
        let mut receipt = self.receipt(id, &mut Vec::new())?;
        let zip_file = zip_in(&base, &receipt)?;
        let manifest: Manifest = load(&base, "manifest.json")?;
        if manifest.id != id || manifest.version != 1 || manifest.excluded != receipt.excluded {
            return Err("Inconsistent archive metadata".into());
        }
        let mut zip = source::open_file(&base, &zip_file)?;
        let tick = || self.checkpoint();
        progress("Verifying saved ZIP");
        if zip.metadata().map_err(err)?.len() != receipt.bytes
            || digest(&mut zip, &tick)? != receipt.sha256
        {
            return Err("Archive checksum mismatch".into());
        }
        let stage = tempfile::Builder::new()
            .prefix("restoring-")
            .tempdir_in(&base)
            .map_err(err)?;
        let pin = quarantine::lock_directory(stage.path())?;
        progress("Restoring into a new folder");
        codec::extract(&mut zip, stage.path(), &manifest, &tick)?;
        progress("Verifying restored files and Git state");
        verify_tree(stage.path(), &manifest, &tick)?;
        let dest = base.join(format!("restore-{}", uuid()));
        self.storage_check()?;
        if self.existing_bundle(id)? != base {
            return Err("Archive location changed".into());
        }
        tick()?;
        drop(pin);
        publish(stage, &dest)?;
        receipt.restored.push(dest);
        Ok(receipt)
    }
}

// A receipt alone does not prove that the current checkout is recoverable.
// Reconstruct the full tree before approval and again before quarantine.
impl Catalog {
    pub(super) fn prove_backup(
        &self,
        r: &ArchiveReceipt,
        files: &[Member],
        git: &Option<String>,
    ) -> Res<[File; 3]> {
        let base = self.existing_bundle(&r.id)?;
        let _pin = quarantine::lock_directory(&base)?;
        let receipt_pin = source::open_file(&base, "receipt.json")?;
        let manifest_pin = source::open_file(&base, "manifest.json")?;
        let current: ArchiveReceipt = load(&base, "receipt.json")?;
        if current.id != r.id
            || current.destination != r.destination
            || current.source != r.source
            || current.sha256 != r.sha256
            || current.bytes != r.bytes
            || current.excluded != r.excluded
        {
            return Err("Archive receipt changed".into());
        }
        let manifest: Manifest = load(&base, "manifest.json")?;
        if r.excluded.iter().any(|p| secret(p)) {
            return Err("The archive leaves out secret files such as .env, so removing this checkout would delete them. Move them somewhere safe first.".into());
        }
        if manifest.version != 1
            || manifest.id != r.id
            || !manifest.excluded.is_empty()
            || !r.excluded.is_empty()
            || manifest.files != files
            || git.is_none()
            || &manifest.git != git
            || zip_in(&base, r).is_err()
        {
            return Err("A complete matching ZIP is required. Archive the current checkout with no omissions.".into());
        }
        let mut zip = source::open_file(&base, &zip_in(&base, r)?)?;
        let tick = || Ok(());
        if zip.metadata().map_err(err)?.len() != r.bytes || digest(&mut zip, &tick)? != r.sha256 {
            return Err("Recovery ZIP checksum mismatch".into());
        }
        let stage = tempfile::Builder::new()
            .prefix("verifying-")
            .tempdir_in(&base)
            .map_err(err)?;
        let _stage_pin = quarantine::lock_directory(stage.path())?;
        codec::extract(&mut zip, stage.path(), &manifest, &tick)?;
        verify_tree(stage.path(), &manifest, &tick)?;
        Ok([zip, receipt_pin, manifest_pin])
    }
}
