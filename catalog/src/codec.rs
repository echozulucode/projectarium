//! Only read Projectarium's own layout against an independently trusted
//! manifest. ZIP filenames are checked as evidence, never used as destinations.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io::{Read, Seek, SeekFrom},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const MANIFEST: &str = "manifest.json";
const LIMIT: usize = 64 * 1024 * 1024;
type Tick<'a> = dyn Fn() -> Res<()> + 'a;

pub(super) fn safe_name(name: &str) -> bool {
    name.len() <= 4096
        && name.split('/').count() <= 128
        && name.split('/').all(|part| {
            let stem = part
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end()
                .to_uppercase();
            let device = stem
                .strip_prefix("COM")
                .or_else(|| stem.strip_prefix("LPT"));
            !part.is_empty()
                && !part.ends_with([' ', '.'])
                && part.encode_utf16().count() <= 255
                && !part.contains(['\\', ':', '*', '?', '<', '>', '|', '"'])
                && !part.chars().any(char::is_control)
                && !matches!(
                    stem.as_str(),
                    "CON" | "AUX" | "NUL" | "PRN" | "CONIN$" | "CONOUT$" | "CLOCK$"
                )
                && !matches!(
                    device,
                    Some(
                        "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                )
        })
}

fn layout(manifest: &Manifest) -> Res<(Vec<u8>, Vec<&Member>)> {
    if manifest.version != 1
        || manifest.id.is_empty()
        || manifest.files.len() + manifest.excluded.len() > 100_000
    {
        return Err("Unsupported archive manifest".into());
    }
    let raw = serde_json::to_vec(manifest).map_err(err)?;
    if raw.len() > LIMIT {
        return Err("Manifest exceeds 64 MiB".into());
    }
    let mut names = BTreeSet::new();
    let mut dirs = BTreeSet::new();
    let mut files = manifest.files.iter().collect::<Vec<_>>();
    files.sort_by_key(|item| &item.path);
    for item in &files {
        if !safe_name(&item.path)
            || !names.insert(item.path.to_uppercase())
            || item
                .path
                .rsplit_once('/')
                .is_some_and(|(p, _)| !dirs.contains(p))
        {
            return Err("Unsafe, colliding or undeclared archive path".into());
        }
        if item.directory {
            if item.bytes != 0 || !item.sha256.is_empty() {
                return Err("Invalid directory metadata".into());
            }
            dirs.insert(item.path.as_str());
        } else if item.sha256.len() != 64
            || !item
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("Invalid member digest".into());
        }
    }
    for path in &manifest.excluded {
        if !safe_name(path) || !names.insert(path.to_uppercase()) {
            return Err("Ambiguous exclusion".into());
        }
    }
    Ok((raw, files))
}

fn name(item: &Member) -> String {
    format!(
        "project/{}{}",
        item.path,
        if item.directory { "/" } else { "" }
    )
}

// Bound both decompression and source reads to exactly the reviewed size,
// including an EOF read to check ZIP CRC and reject appended source data.
fn transfer(
    reader: &mut impl Read,
    writer: &mut impl Write,
    item: &Member,
    tick: &Tick<'_>,
) -> Res<()> {
    let mut hash = Sha256::new();
    let mut remaining = item.bytes;
    let mut buf = [0; 64 * 1024];
    loop {
        tick()?;
        let limit = remaining.saturating_add(1).min(buf.len() as u64) as usize;
        let n = reader.read(&mut buf[..limit]).map_err(err)?;
        if n == 0 {
            break;
        }
        remaining = remaining
            .checked_sub(n as u64)
            .ok_or("Member exceeds expected size")?;
        hash.update(&buf[..n]);
        writer.write_all(&buf[..n]).map_err(err)?;
    }
    if remaining != 0 || format!("{:x}", hash.finalize()) != item.sha256 {
        return Err("Member size or digest changed".into());
    }
    Ok(())
}

pub(super) fn pack(
    root: &Path,
    output: &mut File,
    manifest: &Manifest,
    tick: &Tick<'_>,
) -> Res<()> {
    if output.metadata().map_err(err)?.len() != 0 {
        return Err("Archive output is not empty".into());
    }
    output.rewind().map_err(err)?;
    encode(root, &mut *output, manifest, tick, false)?;
    output.sync_all().map_err(err)
}

fn encode<W: Write + Seek>(
    root: &Path,
    writer: W,
    manifest: &Manifest,
    tick: &Tick<'_>,
    force_large: bool,
) -> Res<()> {
    tick()?;
    let (bytes, items) = layout(manifest)?;
    let mut zip = ZipWriter::new(writer);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o600)
        // Record the permissions above on every platform. The Windows
        // default marks entries as DOS, which drops them.
        .system(zip::System::Unix);
    zip.start_file(MANIFEST, options).map_err(err)?;
    for chunk in bytes.chunks(65536) {
        tick()?;
        zip.write_all(chunk).map_err(err)?;
    }
    for item in items {
        tick()?;
        if item.directory {
            zip.add_directory(name(item), options.unix_permissions(0o700))
                .map_err(err)?;
        } else {
            let mut source = source::open_file(root, &item.path)?;
            // Allow overhead for incompressible DEFLATE streams near 4 GiB.
            zip.start_file(
                name(item),
                options.large_file(force_large || item.bytes >= 4_000_000_000),
            )
            .map_err(err)?;
            transfer(&mut source, &mut zip, item, tick)?;
        }
    }
    tick()?;
    zip.finish().map_err(err)?.flush().map_err(err)
}

fn verify_layout(input: &mut File, raw: &[u8], files: &[&Member], tick: &Tick<'_>) -> Res<()> {
    // No ZIP comments or trailing bytes. Also check the physical entry count
    // because ZIP readers can collapse duplicate central-directory names.
    input.seek(SeekFrom::End(-22)).map_err(err)?;
    let mut end = [0; 22];
    input.read_exact(&mut end).map_err(err)?;
    let count = (files.len() + 1).min(u16::MAX as usize) as u16;
    if end[..8] != *b"PK\x05\x06\0\0\0\0"
        || end[8..10] != count.to_le_bytes()
        || end[10..12] != count.to_le_bytes()
        || end[20..] != [0; 2]
    {
        return Err("Unexpected ZIP trailer or member count".into());
    }
    if files.len() + 1 > u16::MAX as usize {
        // This writer emits the fixed ZIP64 footer and locator without
        // extension data. The classic trailer count saturates at 65535.
        input.seek(SeekFrom::End(-98)).map_err(err)?;
        let mut footer = [0; 76];
        input.read_exact(&mut footer).map_err(err)?;
        let count64 = ((files.len() + 1) as u64).to_le_bytes();
        if footer[..4] != *b"PK\x06\x06"
            || footer[24..32] != count64
            || footer[32..40] != count64
            || footer[56..60] != *b"PK\x06\x07"
        {
            return Err("Unexpected ZIP64 entry count".into());
        }
    }
    let mut archive = ZipArchive::new(&mut *input).map_err(err)?;
    if archive.offset() != 0 || archive.len() != files.len() + 1 {
        return Err("Unexpected ZIP layout".into());
    }
    let mut offset = 0;
    let mut headers = Vec::new();
    for idx in 0..archive.len() {
        tick()?;
        let entry = archive.by_index_raw(idx).map_err(err)?;
        let (expected, size, directory) = if idx == 0 {
            (MANIFEST.to_owned(), raw.len() as u64, false)
        } else {
            let item = files[idx - 1];
            (name(item), item.bytes, item.directory)
        };
        let method = if directory {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let mode = if directory { 0o040700 } else { 0o100600 };
        if entry.name_raw() != expected.as_bytes()
            || entry.name().map_err(err)? != expected
            || entry.size() != size
            || entry.header_start() != offset
            || entry.is_dir() != directory
            || entry.unix_mode() != Some(mode)
            || entry.encrypted()
            || entry.compression() != method
            || !entry.comment().is_empty()
            || directory && (entry.compressed_size() != 0 || entry.crc32() != 0)
        {
            return Err("Unexpected ZIP member, attributes or offsets".into());
        }
        headers.push((offset, expected));
        offset = entry
            .data_start()
            .ok_or("Missing ZIP member data")?
            .checked_add(entry.compressed_size())
            .ok_or("Archive offset overflow")?;
    }
    if offset != archive.central_directory_start() {
        return Err("Unexpected ZIP data".into());
    }
    drop(archive);
    for (offset, expected) in headers {
        tick()?;
        input.seek(SeekFrom::Start(offset)).map_err(err)?;
        let mut header = [0; 30];
        input.read_exact(&mut header).map_err(err)?;
        if header[..4] != *b"PK\x03\x04" || header[26..28] != (expected.len() as u16).to_le_bytes()
        {
            return Err("Invalid local ZIP header".into());
        }
        let mut local = vec![0; expected.len()];
        input.read_exact(&mut local).map_err(err)?;
        if local != expected.as_bytes() {
            return Err("Local and central member names differ".into());
        }
    }
    Ok(())
}

pub(super) fn extract(
    input: &mut File,
    dest: &Path,
    expected: &Manifest,
    tick: &Tick<'_>,
) -> Res<()> {
    tick()?;
    let (raw, items) = layout(expected)?;
    let _lock = quarantine::lock_directory(dest)?;
    if fs::read_dir(dest).map_err(err)?.next().is_some() {
        return Err("Extraction requires an empty directory".into());
    }
    verify_layout(input, &raw, &items, tick)?;
    let mut archive = ZipArchive::new(input).map_err(err)?;
    let mut manifest = archive.by_index(0).map_err(err)?;
    for chunk in raw.chunks(65536) {
        tick()?;
        let mut data = vec![0; chunk.len()];
        manifest.read_exact(&mut data).map_err(err)?;
        if data != chunk {
            return Err("Embedded manifest differs from receipt".into());
        }
    }
    if manifest.read(&mut [0]).map_err(err)? != 0 {
        return Err("Trailing manifest data".into());
    }
    drop(manifest);
    for (index, item) in items.into_iter().enumerate() {
        tick()?;
        let path = dest.join(&item.path);
        #[cfg(windows)]
        let _parent = quarantine::archive_directory(path.parent().ok_or("Invalid destination")?)?;
        if item.directory {
            fs::create_dir(path).map_err(err)?;
        } else {
            let mut options = File::options();
            options.create_new(true).write(true).read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.share_mode(0);
            }
            let mut file = options.open(path).map_err(err)?;
            let mut entry = archive.by_index(index + 1).map_err(err)?;
            transfer(&mut entry, &mut file, item, tick)?;
            file.sync_all().map_err(err)?;
            file.rewind().map_err(err)?;
            transfer(&mut file, &mut std::io::sink(), item, tick)?;
        }
    }
    tick()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor};
    const DATA: &[u8] = b"fixture only\0";
    fn manifest() -> Manifest {
        Manifest {
            version: 1,
            id: "fixture".into(),
            files: vec![
                Member {
                    path: ".git".into(),
                    directory: true,
                    bytes: 0,
                    sha256: String::new(),
                },
                Member {
                    path: ".git/café & test".into(),
                    directory: false,
                    bytes: DATA.len() as u64,
                    sha256: format!("{:x}", Sha256::digest(DATA)),
                },
            ],
            excluded: vec!["ignored.tmp".into()],
            git: None,
        }
    }
    #[test]
    fn unsafe_paths_and_aliases_fail_before_io() {
        let mut m = manifest();
        for bad in [
            "",
            "a/..",
            "../escape",
            "a//b",
            "a\\b",
            "/absolute",
            "C:device",
            "a:stream",
            "com¹.txt",
            "AUX",
            "CONIN$",
            "a.",
            "a ",
            "a/./b",
            "with\0nul",
            "a/*",
        ] {
            assert!(!safe_name(bad), "{bad}");
        }
        m.excluded.push(".GIT/CAFÉ & TEST".into());
        assert!(layout(&m).is_err());
        m.files.remove(0);
        m.excluded.clear();
        assert!(layout(&m).is_err());
    }

    struct Full(Cursor<Vec<u8>>);
    impl Seek for Full {
        fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
            self.0.seek(from)
        }
    }
    impl Write for Full {
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.0.position() + data.len() as u64 > 96 {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.0.write(data)
        }
    }
    #[test]
    fn full_writer_and_cancel_abort() {
        let tmp = tempfile::tempdir().unwrap();
        let mut m = manifest();
        m.files.clear();
        let mut out = Full(Cursor::new(Vec::new()));
        assert!(encode(tmp.path(), &mut out, &m, &|| Ok(()), false).is_err());
        assert!(!out.0.get_ref().is_empty());
        let mut output = tempfile::tempfile().unwrap();
        assert!(pack(tmp.path(), &mut output, &m, &|| Err("Canceled".into())).is_err());
        assert_eq!(output.metadata().unwrap().len(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn canceled_or_changed_source_never_finishes() {
        let root = tempfile::tempdir().unwrap();
        let m = manifest();
        let source = root.path().join(&m.files[1].path);
        fs::create_dir(root.path().join(".git")).unwrap();
        fs::write(&source, DATA).unwrap();
        let mut zip = tempfile::tempfile().unwrap();
        let calls = std::cell::Cell::new(0);
        let result = pack(root.path(), &mut zip, &m, &|| {
            calls.set(calls.get() + 1);
            if calls.get() >= 6 {
                Err("Canceled".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(result.unwrap_err(), "Canceled");
        assert!(zip.metadata().unwrap().len() > 0);
        assert_eq!(fs::read(&source).unwrap(), DATA);
        let mut wrong = m.clone();
        wrong.files[1].sha256 = "0".repeat(64);
        let mut output = tempfile::tempfile().unwrap();
        assert!(pack(root.path(), &mut output, &wrong, &|| Ok(())).is_err());
        assert_eq!(fs::read(&source).unwrap(), DATA);
    }

    // The same fixture packed by the ZIP library used up to 0.2.1 (4.6.1).
    // Archives made before the upgrade must keep restoring.
    const EARLIER: &[&str] = &[
        "504b0304140000000800000021005853f11abb000000090100000d0000006d616e69666573742e6a736f6e5d8f",
        "4d0ec2201085af6266e18a68712214ae625c509851126c0da546637a20cfe1c5c4953fbbc9bcef7dc9bbc385f2",
        "18871eac14100358e0782d532610f54a3482dddde1eccab146ab432cf51f62265f867c035bf24402ba5b79838d",
        "80f1e8365b555198c54f6ded1d3f1f8be5a2927f0e7669fc48247e591aa7b1f5a695ca91c38e43873238a39431",
        "d46a64afd9b064d56087dbd6cb9aa0328c466b69344a98f702e8ead314a86edb413cf443a6b02aa733d4e8bdc7",
        "f6534af30b504b0304140000000000000021000000000000000000000000000d00000070726f6a6563742f2e67",
        "69742f504b0304140000080800000021009865125a0f0000000d0000001900000070726f6a6563742f2e676974",
        "2f636166c3a9202620746573744bcbac28292d4a55c8cfcba9640000504b010214031400000008000000210058",
        "53f11abb000000090100000d00000000000000000000008081000000006d616e69666573742e6a736f6e504b01",
        "021403140000000000000021000000000000000000000000000d0000000000000000000000c041e60000007072",
        "6f6a6563742f2e6769742f504b01021403140000080800000021009865125a0f0000000d000000190000000000",
        "00000000000080811101000070726f6a6563742f2e6769742f636166c3a920262074657374504b050600000000",
        "03000300bd000000570100000000",
    ];
    #[cfg(windows)]
    #[test]
    fn archives_from_earlier_versions_still_restore() {
        let hex = EARLIER.concat();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let mut zip = tempfile::tempfile().unwrap();
        zip.write_all(&bytes).unwrap();
        let m = manifest();
        let dest = tempfile::tempdir().unwrap();
        extract(&mut zip, dest.path(), &m, &|| Ok(())).unwrap();
        assert_eq!(fs::read(dest.path().join(&m.files[1].path)).unwrap(), DATA);
    }

    #[cfg(windows)]
    #[test]
    fn round_trip_and_forced_zip64() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let m = manifest();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(&m.files[1].path), DATA).unwrap();
        for large in [false, true] {
            let mut zip = tempfile::tempfile().unwrap();
            encode(root, &mut zip, &m, &|| Ok(()), large).unwrap();
            let mut archive = ZipArchive::new(&mut zip).unwrap();
            let file = archive.by_index_raw(2).unwrap();
            assert_eq!(
                file.data_start().unwrap()
                    - file.header_start()
                    - 30
                    - file.name_raw().len() as u64,
                if large { 20 } else { 0 }
            );
            drop(file);
            drop(archive);
            let dest = tempfile::tempdir().unwrap();
            extract(&mut zip, dest.path(), &m, &|| Ok(())).unwrap();
            assert_eq!(fs::read(dest.path().join(&m.files[1].path)).unwrap(), DATA);
            assert!(extract(&mut zip, dest.path(), &m, &|| Ok(())).is_err());
            let empty = tempfile::tempdir().unwrap();
            let mut wrong = m.clone();
            wrong.id = "changed".into();
            assert!(extract(&mut zip, empty.path(), &wrong, &|| Ok(())).is_err());
            zip.seek(SeekFrom::Start(30)).unwrap();
            zip.write_all(b"../").unwrap();
            assert!(extract(&mut zip, empty.path(), &m, &|| Ok(())).is_err());
            assert!(fs::read_dir(empty.path()).unwrap().next().is_none());
        }
    }
}

// Cross the real end-of-central-directory entry limit without creating
// tens of thousands of directories on disk.
#[test]
fn zip64_directory_count_round_trip() {
    let root = tempfile::tempdir().unwrap();
    let manifest = Manifest {
        version: 1,
        id: "zip64".into(),
        files: (0..65536)
            .map(|i| Member {
                path: format!("dir-{i:05}"),
                directory: true,
                bytes: 0,
                sha256: String::new(),
            })
            .collect(),
        excluded: vec![],
        git: None,
    };
    let mut zip = tempfile::tempfile().unwrap();
    pack(root.path(), &mut zip, &manifest, &|| Ok(())).unwrap();
    let (raw, files) = layout(&manifest).unwrap();
    verify_layout(&mut zip, &raw, &files, &|| Ok(())).unwrap();
}
