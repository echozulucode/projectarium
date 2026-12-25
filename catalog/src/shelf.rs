//! The Archive section: ZIP files kept in the archive folder.
//!
//! The folder is the index. Every listing walks it again, so a ZIP the owner
//! drops in appears and one moved out disappears. Each ZIP's file list is
//! read from its central directory once and kept as one small JSON file in
//! the catalog home (`ArchiveIndex`), keyed by path, size and modified time.
//! A list whose ZIP is gone is deleted at the next listing. Nothing here
//! writes inside the archive folder or deletes a ZIP.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek},
    sync::{Mutex, OnceLock},
    time::UNIX_EPOCH,
};

/// Cache format; raise it when `ShelfFile` changes.
const LIST_VERSION: u32 = 1;
/// Folders below the archive folder that are searched for ZIP files.
const DEPTH: usize = 4;
/// Largest text shown by a preview.
pub const PREVIEW_BYTES: u64 = 256 * 1024;
/// Most files returned by one search.
pub const SEARCH_LIMIT: usize = 500;

/// One ZIP in the archive folder.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ShelfArchive {
    /// Stable for this location: the path below the catalog home, with `/`.
    pub id: String,
    /// The project name for a ZIP Projectarium made, else the file name.
    pub name: String,
    /// The path below the archive folder, as the owner sees it.
    pub relative: String,
    /// Projectarium made it (an `archive-<id>/` bundle with its receipt).
    pub bundle: bool,
    /// Where the project was, from the bundle receipt.
    pub source: Option<PathBuf>,
    pub bytes: u64,
    /// Seconds since 1970 of the ZIP file.
    pub modified: i64,
    /// Files and folders inside; absent until listed or when unreadable.
    pub files: Option<u64>,
    /// Bytes once unpacked.
    pub unpacked: Option<u64>,
    /// A cloud placeholder: listed but not opened, so it is not downloaded.
    pub offline: bool,
    /// Private files (`.env`, keys) kept beside a bundle's ZIP in its
    /// `private` folder. Counted only; never listed or opened.
    pub private: u64,
    /// Why the contents could not be read.
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShelfFile {
    /// The name stored in the ZIP, with `/`.
    pub path: String,
    pub directory: bool,
    pub bytes: u64,
    pub packed: u64,
    /// `YYYY-MM-DD HH:MM` as stored in the ZIP (local time, no zone).
    pub modified: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ShelfListing {
    pub location: PathBuf,
    pub archives: Vec<ShelfArchive>,
    /// File lists dropped because their ZIP is gone.
    pub dropped: usize,
}

#[derive(Debug, Serialize)]
pub struct ShelfContents {
    pub archive: ShelfArchive,
    pub files: Vec<ShelfFile>,
}

#[derive(Debug, Serialize)]
pub struct ShelfMatch {
    pub archive: ShelfArchive,
    /// The archive name itself matched.
    pub named: bool,
    pub files: Vec<ShelfFile>,
    /// Matching files left out by the limit.
    pub more: usize,
}

#[derive(Debug, Serialize)]
pub struct ShelfPreview {
    pub path: String,
    pub bytes: u64,
    /// UTF-8 text, when the start of the file is text.
    pub text: Option<String>,
    pub truncated: bool,
}

#[derive(Serialize, Deserialize)]
struct SavedList {
    version: u32,
    zip: PathBuf,
    bytes: u64,
    modified: i64,
    files: Vec<ShelfFile>,
}

#[derive(Deserialize)]
struct BundleReceipt {
    source: PathBuf,
    #[serde(default)]
    destination: PathBuf,
}

type Lists = HashMap<PathBuf, (u64, i64, Arc<Vec<ShelfFile>>)>;
fn memory() -> &'static Mutex<Lists> {
    static LISTS: OnceLock<Mutex<Lists>> = OnceLock::new();
    LISTS.get_or_init(Default::default)
}

fn staging(name: &str) -> bool {
    ["packing-", "verifying-", "restoring-", "."]
        .iter()
        .any(|p| name.starts_with(p))
}

fn is_zip(name: &str) -> bool {
    name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".zip")
}

fn stamp(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

// Change key for a saved list: size and modified time to the nanosecond.
fn version(meta: &fs::Metadata) -> (u64, i64) {
    let nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64);
    (meta.len(), nanos)
}

fn when(t: Option<zip::DateTime>) -> Option<String> {
    let t = t?;
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute()
    ))
}

/// Reads the central directory: names, sizes and dates, no contents.
pub fn list_zip(path: &Path) -> Res<Vec<ShelfFile>> {
    let file = File::open(path).map_err(err)?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(err)?;
    let mut files = match central(&zip, path) {
        Some(files) => files,
        // Anything unusual: ask the ZIP reader entry by entry (slower, it
        // visits every local header).
        None => {
            let mut files = Vec::with_capacity(zip.len());
            for i in 0..zip.len() {
                let entry = zip.by_index_raw(i).map_err(err)?;
                files.push(ShelfFile {
                    path: entry.name().map_err(err)?.replace('\\', "/"),
                    directory: entry.is_dir(),
                    bytes: entry.size(),
                    packed: entry.compressed_size(),
                    modified: when(entry.last_modified()),
                });
            }
            files
        }
    };
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

// One sequential read of the central directory the ZIP reader already
// located. Names come from the reader (it decodes CP437 and UTF-8), sizes
// and dates from each record. `None` when anything disagrees.
fn central<R: Read + Seek>(zip: &zip::ZipArchive<R>, path: &Path) -> Option<Vec<ShelfFile>> {
    let count = zip.len();
    let start = zip.central_directory_start();
    let names: Vec<String> = (0..count)
        .map(|i| Some(zip.name_for_index(i)?.ok()?.replace('\\', "/")))
        .collect::<Option<_>>()?;
    let mut reader = File::open(path).ok()?;
    reader.seek(std::io::SeekFrom::Start(start)).ok()?;
    let mut reader = std::io::BufReader::with_capacity(256 * 1024, reader);
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let mut files = Vec::with_capacity(count);
    let mut head = [0u8; 46];
    for name in names {
        reader.read_exact(&mut head).ok()?;
        if u32_at(&head, 0) != 0x0201_4b50 {
            return None;
        }
        let (time, date) = (u16_at(&head, 12), u16_at(&head, 14));
        let mut packed = u32_at(&head, 20) as u64;
        let mut bytes = u32_at(&head, 24) as u64;
        let (n, e, c) = (
            u16_at(&head, 28) as usize,
            u16_at(&head, 30) as usize,
            u16_at(&head, 32) as usize,
        );
        let mut rest = vec![0u8; n + e + c];
        reader.read_exact(&mut rest).ok()?;
        let raw = String::from_utf8_lossy(&rest[..n]).replace('\\', "/");
        if raw != name && rest[..n].is_ascii() {
            return None;
        }
        // ZIP64: the real sizes are in extra field 0x0001, in this order.
        if bytes == u32::MAX as u64 || packed == u32::MAX as u64 {
            let mut extra = &rest[n..n + e];
            let mut found = false;
            while extra.len() >= 4 {
                let (id, len) = (u16_at(extra, 0), u16_at(extra, 2) as usize);
                let body = extra.get(4..4 + len)?;
                if id == 1 {
                    let mut at = 0;
                    let mut next = || {
                        let v = u64::from_le_bytes(body.get(at..at + 8)?.try_into().ok()?);
                        at += 8;
                        Some(v)
                    };
                    if bytes == u32::MAX as u64 {
                        bytes = next()?;
                    }
                    if packed == u32::MAX as u64 {
                        packed = next()?;
                    }
                    found = true;
                    break;
                }
                extra = &extra[4 + len..];
            }
            if !found {
                return None;
            }
        }
        let modified = (date != 0).then(|| {
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                1980 + (date >> 9),
                (date >> 5) & 15,
                date & 31,
                time >> 11,
                (time >> 5) & 63
            )
        });
        files.push(ShelfFile {
            directory: name.ends_with('/'),
            path: name,
            bytes,
            packed,
            modified,
        });
    }
    Some(files)
}

// Files below a bundle's `private` folder, without following links.
fn private_count(bundle: &Path) -> u64 {
    let mut count = 0;
    let mut stack = vec![bundle.join("private")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            match fs::symlink_metadata(entry.path()) {
                Ok(m) if m.is_dir() && !linked(&m) => stack.push(entry.path()),
                Ok(m) if !m.is_dir() => count += 1,
                _ => {}
            }
        }
    }
    count
}

struct Found {
    id: String,
    path: PathBuf,
    relative: String,
    bundle: Option<PathBuf>,
    meta: fs::Metadata,
}

// A receipt can have been written on another OS. Use its Windows path
// separators only for an absolute drive or UNC path; native names are unchanged.
fn receipt_source_name(path: &Path) -> Option<String> {
    let value = path.to_string_lossy();
    let bytes = value.as_bytes();
    if bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(b'/' | b'\\'))
    {
        return receipt_windows_leaf(&value[3..]);
    }
    if let Some(unc) = value.strip_prefix(r"\\") {
        let mut parts = unc.split(['/', '\\']).filter(|part| !part.is_empty());
        parts.next()?;
        parts.next()?;
        return parts
            .rfind(|part| *part != ".")
            .filter(|part| *part != "..")
            .map(str::to_owned);
    }
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn receipt_windows_leaf(path: &str) -> Option<String> {
    path.rsplit(['/', '\\'])
        .find(|part| !part.is_empty() && *part != ".")
        .filter(|part| *part != "..")
        .map(str::to_owned)
}

#[test]
fn receipt_source_name_is_portable() {
    for (source, expected) in [
        (r"C:\code\fixture-crate", Some("fixture-crate")),
        ("C:/code/fixture-crate/", Some("fixture-crate")),
        (r"\\server\share\work\demo", Some("demo")),
        (r"\\server\share", None),
        (r"C:\", None),
        ("/home/user/native-project", Some("native-project")),
    ] {
        assert_eq!(receipt_source_name(Path::new(source)).as_deref(), expected);
    }
}

impl Catalog {
    fn shelf_cache(&self) -> PathBuf {
        self.home.join("ArchiveIndex")
    }

    // Walks the archive folder (and legacy bundles in the catalog home)
    // without following links. Never creates a folder.
    fn shelf_walk(&self) -> Res<Vec<Found>> {
        let location = self.archive_location();
        let mut found = Vec::new();
        let mut stack = vec![(location.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            let entries = match fs::read_dir(&dir) {
                Ok(e) => e,
                Err(e) if dir == location && e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(err(e)),
            };
            for entry in entries {
                let entry = entry.map_err(err)?;
                let Some(name) = entry.file_name().to_str().map(String::from) else {
                    continue;
                };
                let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                    continue;
                };
                if meta.is_dir() {
                    // A bundle's private files (.env, keys) are kept beside
                    // its ZIP; never index or list them.
                    let private = name == "private"
                        && dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("archive-"));
                    if depth < DEPTH && !staging(&name) && !linked(&meta) && !private {
                        stack.push((entry.path(), depth + 1));
                    }
                    continue;
                }
                // Links are skipped; an online-only cloud file is listed.
                let reparse = linked(&meta) && !locations::placeholder(&meta);
                if !is_zip(&name) || reparse || !meta.is_file() {
                    continue;
                }
                let path = entry.path();
                let relative = path
                    .strip_prefix(&location)
                    .map_err(err)?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                // A bundle's ZIP: `project.zip` before PA-I72, named by
                // project and date after; the receipt beside it marks it.
                let bundle = ((name == "project.zip" || dir.join("receipt.json").is_file())
                    && dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("archive-")))
                .then(|| dir.clone());
                found.push(Found {
                    id: format!("Archives/{relative}"),
                    path,
                    relative,
                    bundle,
                    meta,
                });
            }
        }
        // Bundles made before the Archives folder existed.
        for entry in fs::read_dir(&self.home).map_err(err)? {
            let entry = entry.map_err(err)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("archive-") {
                continue;
            }
            // `project.zip`, or the dated name the receipt records.
            let file = fs::read(entry.path().join("receipt.json"))
                .ok()
                .and_then(|raw| serde_json::from_slice::<BundleReceipt>(&raw).ok())
                .and_then(|r| {
                    let n = r.destination.file_name()?.to_str()?.to_string();
                    is_zip(&n).then_some(n)
                })
                .unwrap_or_else(|| "project.zip".into());
            let path = entry.path().join(&file);
            match (
                fs::symlink_metadata(entry.path()),
                fs::symlink_metadata(&path),
            ) {
                (Ok(d), Ok(meta)) if d.is_dir() && !linked(&d) && meta.is_file() => {
                    found.push(Found {
                        id: format!("{name}/{file}"),
                        relative: format!("{name}/{file}"),
                        bundle: Some(entry.path()),
                        path,
                        meta,
                    })
                }
                _ => {}
            }
        }
        found.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(found)
    }

    fn saved_name(&self, zip: &Path) -> PathBuf {
        let key = Sha256::digest(zip.to_string_lossy().as_bytes());
        let hex: String = key[..12].iter().map(|b| format!("{b:02x}")).collect();
        self.shelf_cache().join(format!("{hex}.json"))
    }

    // The file list for one ZIP: memory, then the saved JSON, then the ZIP.
    fn shelf_list(&self, f: &Found) -> Res<Arc<Vec<ShelfFile>>> {
        let (bytes, modified) = version(&f.meta);
        if let Some((b, m, files)) = memory().lock().map_err(err)?.get(&f.path) {
            if (*b, *m) == (bytes, modified) {
                return Ok(files.clone());
            }
        }
        let saved = self.saved_name(&f.path);
        let reuse = fs::read(&saved)
            .ok()
            .and_then(|raw| serde_json::from_slice::<SavedList>(&raw).ok())
            .filter(|s| {
                s.version == LIST_VERSION
                    && s.zip == f.path
                    && (s.bytes, s.modified) == (bytes, modified)
            });
        let files = match reuse {
            Some(s) => s.files,
            None => {
                if locations::placeholder(&f.meta) {
                    return Err(
                        "Online-only file. Make it available offline to look inside.".into(),
                    );
                }
                let files = list_zip(&f.path)?;
                let record = SavedList {
                    version: LIST_VERSION,
                    zip: f.path.clone(),
                    bytes,
                    modified,
                    files,
                };
                // A failed save only costs a reread next time.
                if fs::create_dir_all(self.shelf_cache()).is_ok() {
                    if let Ok(mut tmp) = tempfile::NamedTempFile::new_in(self.shelf_cache()) {
                        let mut out = std::io::BufWriter::new(tmp.as_file_mut());
                        let written =
                            serde_json::to_writer(&mut out, &record).is_ok() && out.flush().is_ok();
                        drop(out);
                        if written {
                            let _ = tmp.persist(&saved);
                        }
                    }
                }
                record.files
            }
        };
        let files = Arc::new(files);
        memory()
            .lock()
            .map_err(err)?
            .insert(f.path.clone(), (bytes, modified, files.clone()));
        Ok(files)
    }

    fn shelf_entry(&self, f: &Found, list: &Res<Arc<Vec<ShelfFile>>>) -> ShelfArchive {
        let source = f.bundle.as_ref().and_then(|dir| {
            let raw = fs::read(dir.join("receipt.json")).ok()?;
            serde_json::from_slice::<BundleReceipt>(&raw)
                .ok()
                .map(|r| r.source)
        });
        let name = source
            .as_deref()
            .and_then(receipt_source_name)
            .unwrap_or_else(|| {
                let file = f.relative.rsplit('/').next().unwrap_or(&f.relative);
                file[..file.len() - 4].to_string()
            });
        ShelfArchive {
            id: f.id.clone(),
            name,
            relative: f.relative.clone(),
            bundle: f.bundle.is_some(),
            source,
            bytes: f.meta.len(),
            modified: stamp(&f.meta),
            files: list.as_ref().ok().map(|l| l.len() as u64),
            unpacked: list.as_ref().ok().map(|l| l.iter().map(|x| x.bytes).sum()),
            offline: locations::placeholder(&f.meta),
            private: f.bundle.as_deref().map_or(0, private_count),
            problem: list.as_ref().err().cloned(),
        }
    }

    /// Every ZIP in the archive folder, newest first. File lists whose ZIP
    /// is gone are dropped.
    pub fn shelf(&self) -> Res<ShelfListing> {
        let found = self.shelf_walk()?;
        let mut archives = Vec::with_capacity(found.len());
        let mut keep = HashSet::new();
        for f in &found {
            let list = self.shelf_list(f);
            keep.insert(self.saved_name(&f.path));
            archives.push(self.shelf_entry(f, &list));
        }
        let mut dropped = 0;
        if let Ok(entries) = fs::read_dir(self.shelf_cache()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "json")
                    && !keep.contains(&path)
                    && fs::remove_file(&path).is_ok()
                {
                    dropped += 1;
                }
            }
        }
        let present: HashSet<_> = found.iter().map(|f| f.path.clone()).collect();
        memory()
            .lock()
            .map_err(err)?
            .retain(|p, _| present.contains(p));
        archives.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.id.cmp(&b.id)));
        Ok(ShelfListing {
            location: self.archive_location(),
            archives,
            dropped,
        })
    }

    fn shelf_find(&self, id: &str) -> Res<Found> {
        self.shelf_walk()?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| "That ZIP is no longer in the archive folder.".into())
    }

    /// The folder to show for one ZIP, or the archive folder itself, which
    /// is created when missing so ZIPs can be dropped into it.
    pub fn shelf_folder(&self, id: Option<&str>) -> Res<PathBuf> {
        match id {
            Some(id) => Ok(self
                .shelf_find(id)?
                .path
                .parent()
                .ok_or("Missing folder")?
                .to_path_buf()),
            None => {
                let location = self.archive_location();
                fs::create_dir_all(&location).map_err(err)?;
                checked_directory(&location)?;
                Ok(location)
            }
        }
    }

    /// The files inside one ZIP.
    pub fn shelf_files(&self, id: &str) -> Res<ShelfContents> {
        let f = self.shelf_find(id)?;
        let list = self.shelf_list(&f);
        let archive = self.shelf_entry(&f, &list);
        Ok(ShelfContents {
            archive,
            files: list?.as_ref().clone(),
        })
    }

    /// Files whose path contains every word of `query` (any case), across
    /// all archives. An archive whose name matches is returned too.
    pub fn shelf_search(&self, query: &str) -> Res<Vec<ShelfMatch>> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        if words.is_empty() {
            return Ok(vec![]);
        }
        let hit = |s: &str| {
            let s = s.to_lowercase();
            words.iter().all(|w| s.contains(w.as_str()))
        };
        let mut left = SEARCH_LIMIT;
        let mut out = Vec::new();
        for f in self.shelf_walk()? {
            let list = self.shelf_list(&f);
            let archive = self.shelf_entry(&f, &list);
            let named = hit(&archive.name) || hit(&archive.relative);
            let mut files = Vec::new();
            let mut more = 0;
            if let Ok(list) = &list {
                for file in list.iter().filter(|x| hit(&x.path)) {
                    if left == 0 {
                        more += 1;
                    } else {
                        left -= 1;
                        files.push(file.clone());
                    }
                }
            }
            if named || !files.is_empty() || more > 0 {
                out.push(ShelfMatch {
                    archive,
                    named,
                    files,
                    more,
                });
            }
        }
        out.sort_by_key(|m| std::cmp::Reverse(m.archive.modified));
        Ok(out)
    }

    fn shelf_open(&self, id: &str, entry: &str) -> Res<(zip::ZipArchive<File>, usize)> {
        let f = self.shelf_find(id)?;
        if locations::placeholder(&f.meta) {
            return Err("Online-only file. Make it available offline to look inside.".into());
        }
        let zip = zip::ZipArchive::new(File::open(&f.path).map_err(err)?).map_err(err)?;
        let index = zip
            .index_for_name(entry)
            .or_else(|| zip.index_for_name(&entry.replace('/', "\\")))
            .ok_or("That file is not in the ZIP.")?;
        Ok((zip, index))
    }

    /// The start of one file inside a ZIP, as text when it is text. Reads
    /// at most `PREVIEW_BYTES` of it.
    pub fn shelf_preview(&self, id: &str, entry: &str) -> Res<ShelfPreview> {
        let (mut zip, index) = self.shelf_open(id, entry)?;
        let file = zip.by_index(index).map_err(err)?;
        if file.is_dir() {
            return Err("That is a folder.".into());
        }
        let bytes = file.size();
        let mut head = Vec::new();
        file.take(PREVIEW_BYTES)
            .read_to_end(&mut head)
            .map_err(err)?;
        let truncated = bytes > head.len() as u64;
        let text = if head.iter().take(8192).any(|&b| b == 0) {
            None
        } else {
            match String::from_utf8(head) {
                Ok(s) => Some(s),
                // A cut in the middle of a character is still text.
                Err(e) if truncated && e.utf8_error().error_len().is_none() => {
                    let valid = e.utf8_error().valid_up_to();
                    let mut v = e.into_bytes();
                    v.truncate(valid);
                    String::from_utf8(v).ok()
                }
                Err(_) => None,
            }
        };
        Ok(ShelfPreview {
            path: entry.into(),
            bytes,
            text,
            truncated,
        })
    }

    /// Writes one file from a ZIP to `destination`, which the owner chose in
    /// a save dialog. Written beside it first, then moved into place, so a
    /// failed or corrupt read leaves nothing half written. Returns bytes.
    pub fn shelf_extract(&self, id: &str, entry: &str, destination: &Path) -> Res<u64> {
        let parent = destination
            .parent()
            .filter(|p| p.is_dir())
            .ok_or("Choose a folder that exists.")?;
        let (mut zip, index) = self.shelf_open(id, entry)?;
        let mut file = zip.by_index(index).map_err(err)?;
        if file.is_dir() {
            return Err("That is a folder.".into());
        }
        let mut tmp = tempfile::Builder::new()
            .prefix(".projectarium-")
            .tempfile_in(parent)
            .map_err(err)?;
        // The ZIP reader checks the CRC when it reaches the end.
        let n = std::io::copy(&mut file, tmp.as_file_mut()).map_err(err)?;
        if n != file.size() {
            return Err("The ZIP entry is damaged.".into());
        }
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist(destination).map_err(|e| err(e.error))?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    // The quick central directory read must agree with the ZIP reader,
    // including ZIP64 sizes and non-ASCII names.
    #[test]
    fn central_directory_matches_reader() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.zip");
        let mut w = zip::ZipWriter::new(File::create(&path).unwrap());
        let plain = zip::write::SimpleFileOptions::default();
        w.add_directory("dir/", plain).unwrap();
        w.start_file("dir/notes.txt", plain).unwrap();
        w.write_all(b"hello hello hello").unwrap();
        w.start_file("dir/große Datei.bin", plain.large_file(true))
            .unwrap();
        w.write_all(&[7; 5000]).unwrap();
        w.finish().unwrap();

        let mut zip = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let quick = central(&zip, &path).expect("quick path");
        for (i, q) in quick.iter().enumerate() {
            let e = zip.by_index_raw(i).unwrap();
            assert_eq!(q.path, e.name().unwrap());
            assert_eq!(q.bytes, e.size());
            assert_eq!(q.packed, e.compressed_size());
            assert_eq!(q.directory, e.is_dir());
            assert_eq!(q.modified, when(e.last_modified()));
        }
        assert_eq!(quick.len(), 3);
    }
}
