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
        let guard = self.writer()?;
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
                .join("project.zip"),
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
        // Secrets never enter the ZIP, whatever was chosen.
        skip.extend(plan.secrets.iter());
        let excluded: Vec<String> = excluded
            .iter()
            .chain(plan.secrets.iter())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        progress("Rechecking source");
        self.revalidate_archive(&checkout, &plan)?;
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
        if present(&out)? || present(&self.home.join(&name))? {
            return Err("Archive already exists".into());
        }
        let manifest = Manifest {
            version: 1,
            id: id.into(),
            files: plan
                .files
                .iter()
                .filter(|m| !skip.contains(&m.path))
                .cloned()
                .collect(),
            excluded: excluded.clone(),
            git: plan.git.clone(),
        };
        let stage = tempfile::Builder::new()
            .prefix("packing-")
            .tempdir_in(&location)
            .map_err(err)?;
        let tick = || self.checkpoint();
        let _stage_lock = quarantine::lock_directory(stage.path())?;
        let path = stage.path().join("project.zip");
        let mut zip = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(err)?;
        progress("Packing ZIP");
        tick()?;
        codec::pack(&plan.source, &mut zip, &manifest, &tick)?;
        drop(zip);
        let mut zip = source::open_file(stage.path(), "project.zip")?;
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
        self.revalidate_archive(&checkout, &plan)?;
        let receipt = ArchiveReceipt {
            bundle_id: Some(checked_directory(stage.path())?),
            id: id.into(),
            source: plan.source,
            destination: plan.destination,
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
        if r.id != id || r.destination != base.join("project.zip") {
            return Err("Invalid archive receipt".into());
        }
        let zip = source::open_file(&base, "project.zip")?;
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
        let mut zip = source::open_file(&base, "project.zip")?;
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
                        Ok(r) if r.destination == entry.path().join("project.zip") => {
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
    pub fn restore_archive(&self, id: &str, progress: &dyn Fn(&str)) -> Res<ArchiveReceipt> {
        let _guard = self.begin_archive()?;
        let base = self.existing_bundle(id)?;
        let _lock = quarantine::lock_directory(&base)?;
        let mut receipt = self.receipt(id, &mut Vec::new())?;
        if receipt.destination != base.join("project.zip") {
            return Err("Archive location changed".into());
        }
        let manifest: Manifest = load(&base, "manifest.json")?;
        if manifest.id != id || manifest.version != 1 || manifest.excluded != receipt.excluded {
            return Err("Inconsistent archive metadata".into());
        }
        let mut zip = source::open_file(&base, "project.zip")?;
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
            || base.join("project.zip") != r.destination
        {
            return Err("A complete matching ZIP is required. Archive the current checkout with no omissions.".into());
        }
        let mut zip = source::open_file(&base, "project.zip")?;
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
