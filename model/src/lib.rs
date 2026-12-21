use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub type RootId = String;
pub type CheckoutId = String;
pub type IndexGeneration = i64;
pub type Res<T> = Result<T, String>;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Root {
    pub id: RootId,
    pub path: PathBuf,
    pub folders: bool,
    pub nested: bool,
    #[serde(default)]
    pub single: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryKind {
    #[default]
    Git,
    Worktree,
    Nested,
    Submodule,
    Bare,
    Folder,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Candidate {
    pub id: CheckoutId,
    pub path: PathBuf,
    pub kind: DiscoveryKind,
    pub group: Option<String>,
    pub parent: Option<String>,
    pub commit: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Counters {
    pub dirs: u64,
    pub git: u64,
    pub bytes: u64,
    pub readmes: u64,
    /// Projects found, by kind.
    pub projects: u64,
    pub repositories: u64,
    pub folders: u64,
    /// Repositories checked in parallel, and by how many workers.
    pub jobs: u64,
    pub workers: u64,
    /// Milliseconds: until the first project was found, waiting for Git
    /// (summed over workers), publishing to the index, and in total.
    pub first_ms: u64,
    pub git_ms: u64,
    pub publish_ms: u64,
    pub total_ms: u64,
    /// Folders left out because they are linked, unreadable or hold a
    /// broken Git pointer (for example a worktree whose repository was
    /// deleted). They are not projects and do not make a pass partial.
    pub skipped: u64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScanOutcome {
    #[default]
    Stale,
    Scanning,
    Complete,
    Canceled,
    Unavailable,
    Partial,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScanEvent {
    pub root: RootId,
    pub outcome: ScanOutcome,
    pub counters: Counters,
    pub message: String,
    /// Unix seconds when this pass began. A project last confirmed before
    /// the start of the latest finished pass is stale.
    #[serde(default)]
    pub started: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Batch {
    pub projects: Vec<Candidate>,
    pub event: ScanEvent,
    /// Folders outside repositories that discovery listed, with their
    /// modification time (ms). A folder's time moves when an entry is added,
    /// removed or renamed in it, so comparing these finds new and removed
    /// projects without walking the root again.
    #[serde(default)]
    pub walked: Vec<(PathBuf, i64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RootState {
    pub root: Root,
    pub last: ScanEvent,
    pub generation: IndexGeneration,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub candidate: Candidate,
    pub roots: Vec<RootId>,
    pub title: String,
    pub snippet: String,
    pub license: String,
    pub license_evidence: String,
    pub first_seen: i64,
    pub checked: i64,
    pub stale: bool,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Detail {
    pub project: ProjectSummary,
    pub readme: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub text: String,
    pub root: Option<String>,
    pub license: Option<String>,
    pub since: Option<i64>,
    pub until: Option<i64>,
}
pub type Progress<'a> = dyn Fn(ScanEvent) + Send + Sync + 'a;

pub fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0 || locations::placeholder(m)
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}
pub fn plain_path(path: &Path) -> Res<PathBuf> {
    dunce::canonicalize(path).map_err(|e| e.to_string())
}
pub fn identity(path: &Path) -> Res<String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if linked(&meta) {
        return Err("Linked paths are excluded".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::*;
        let f = fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| e.to_string())?;
        let mut data = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the file owns a live handle and data is writable for the duration of the call.
        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut data) } != 0
            && (data.nFileIndexHigh | data.nFileIndexLow) != 0
        {
            return Ok(format!(
                "w-{:08x}-{:08x}{:08x}",
                data.dwVolumeSerialNumber, data.nFileIndexHigh, data.nFileIndexLow
            ));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.ino() != 0 {
            return Ok(format!("u-{:x}-{:x}", meta.dev(), meta.ino()));
        }
    }
    Ok(format!(
        "path-{}",
        plain_path(path)?
            .to_str()
            .ok_or("Unsupported path encoding")?
    ))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Activity {
    pub id: CheckoutId,
    pub checked: i64,
    pub months: u32,
    pub since: i64,
    pub rating: String,
    pub confidence: String,
    pub scope: String,
    pub recent_paths: Option<u64>,
    pub last_write: Option<i64>,
    #[serde(default)]
    pub folder_modified: Option<i64>,
    pub last_commit: Option<i64>,
    pub staged: Option<bool>,
    pub unstaged: Option<bool>,
    pub untracked: Option<bool>,
    pub ignored: Option<bool>,
    pub shallow: Option<bool>,
    pub detached: Option<bool>,
    pub notes: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewMode {
    Artifacts,
    Squeaky,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PreviewItem {
    pub path: String,
    pub group: String,
    pub decision: String,
    pub reason: String,
    pub rule: Option<String>,
    pub bytes: Option<u64>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Inspection {
    pub items: Vec<PreviewItem>,
    pub blockers: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectPreview {
    pub id: CheckoutId,
    pub path: PathBuf,
    pub head: Option<String>,
    pub index_stamp: Option<String>,
    pub inspection: Inspection,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PreviewPlan {
    pub version: u32,
    pub operation_id: String,
    pub checked: i64,
    pub expires: i64,
    pub mode: PreviewMode,
    pub projects: Vec<ProjectPreview>,
}

/// Never resolve a package-manager override on disk. A configured cache may be
/// shared even when it happens to live below a selected checkout.
#[derive(Default, Serialize)]
pub struct SharedPaths(Vec<PathBuf>);
impl SharedPaths {
    pub fn configured() -> Self {
        Self(
            [
                "CARGO_HOME",
                "CARGO_TARGET_DIR",
                "CARGO_BUILD_TARGET_DIR",
                "CARGO_BUILD_BUILD_DIR",
                "NPM_CONFIG_CACHE",
                "npm_config_cache",
                "PIP_CACHE_DIR",
                "PNPM_HOME",
                "YARN_CACHE_FOLDER",
            ]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| Self::key(&p))
            .collect(),
        )
    }
    fn key(p: &Path) -> PathBuf {
        #[cfg(windows)]
        {
            PathBuf::from(p.to_string_lossy().to_lowercase())
        }
        #[cfg(not(windows))]
        {
            p.to_owned()
        }
    }
    pub fn contains(&self, path: &Path) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let key = Self::key(path);
        self.0.iter().any(|p| key.starts_with(p))
    }
}

fn empty_path(path: &Path) -> bool {
    path.as_os_str().is_empty()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CleanupEntry {
    pub object_id: String,
    /// Evidence comparison hint for display only. Never an approval token.
    pub revision_hint: String,
    pub recommended: bool,
    pub directory: bool,
    pub head: String,
    pub index_stamp: String,
    pub id: String,
    pub checkout_id: String,
    pub source: PathBuf,
    #[serde(default, skip_serializing_if = "empty_path")]
    pub destination: PathBuf,
    pub bytes: u64,
    pub reason: String,
    /// Sent to the Recycle Bin instead of deleted (Deep clean's ignored items).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recycle: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct CleanupOptions {
    pub direct_confirmation: bool,
    pub warnings: Vec<String>,
    pub version: u32,
    pub operation_id: String,
    pub expires: i64,
    pub mode: PreviewMode,
    pub entries: Vec<CleanupEntry>,
    pub exclusions: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct CleanupReview {
    pub plan: CleanupOptions,
    pub phrase: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct ReceiptItem {
    pub deleted_bytes: u64,
    pub reclaimed_bytes: u64,
    pub entry: CleanupEntry,
    pub status: String,
    pub message: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct ActionReceipt {
    pub permanent: bool,
    pub version: u32,
    pub operation_id: String,
    pub mode: PreviewMode,
    pub finished: i64,
    pub receipt_path: PathBuf,
    pub items: Vec<ReceiptItem>,
    pub exclusions: Vec<String>,
}

pub mod locations;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GitSignals {
    pub remote: String, // origin | no_remote | no_origin | local | unknown | not_applicable
    pub origin: Option<String>, // opaque group key
    pub stashes: Option<u64>,
    pub local_commits: Option<u64>, // unreachable from local remote-tracking refs
    pub missing_upstream: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub id: CheckoutId,
    pub git: GitSignals,
    pub activity: Activity,
    pub protected: bool,
}

/// Parent for disposable test directories. Windows Temp is a protected location.
#[doc(hidden)]
pub fn fixture_base() -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(std::env::var_os("USERPROFILE").expect("fixture parent"))
    }
    #[cfg(not(windows))]
    {
        std::env::temp_dir()
    }
}

/// A project whose saved display results wait for the next scheduled or
/// explicit pass. Never an authorization for any action.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingProject {
    pub id: CheckoutId,
    /// First and latest change since the last pass (Unix ms).
    pub since: i64,
    pub latest: i64,
    /// `changed`, `metadata`, `cleanup` or `restart`.
    pub reason: String,
}

/// Saved cleanup estimates for one project, read without starting a review.
/// Display only. Deep clean may include what Clean offers, so the two are
/// alternatives and never added together.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CleanupPotential {
    pub id: CheckoutId,
    /// Saved Clean estimate (recognized build and dependency folders).
    pub clean: Option<u64>,
    pub clean_checked: Option<i64>,
    /// Saved Deep clean estimate from the last Deep clean review, if any.
    pub deep: Option<u64>,
    pub deep_checked: Option<i64>,
    /// The saved Deep clean review found only protected or blocked items.
    pub blocked: bool,
    /// The project changed or was cleaned since these were saved.
    pub pending: bool,
}
