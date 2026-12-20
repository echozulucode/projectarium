//! Optional restart hint for cleanup inventory. Never used for authorization.
//! Read only numeric NTFS identifiers from the journal. Never resolve a journal
//! name or open a changed path outside the project. Any gap means a cache miss.
use std::path::Path;

#[cfg(not(windows))]
pub(super) fn capture(_: &Path) -> Option<String> {
    None
}
#[cfg(not(windows))]
pub(super) fn unchanged(_: &Path, _: &str) -> bool {
    false
}
#[cfg(windows)]
pub(super) use ntfs::{capture, unchanged};

#[cfg(windows)]
mod ntfs {
    use super::*;
    use model::locations;
    use std::{
        collections::BTreeSet,
        ffi::OsString,
        fs::{File, OpenOptions},
        mem::{offset_of, size_of},
        os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
        path::{Component, Prefix},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::ERROR_NO_MORE_FILES,
        Storage::FileSystem::*,
        System::{Ioctl::*, IO::DeviceIoControl},
    };

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Cursor {
        root: String,
        journal: u64,
        start: i64,
        ids: BTreeSet<u64>,
    }

    fn volume(path: &Path) -> Option<(File, USN_JOURNAL_DATA_V0, String)> {
        let Component::Prefix(p) = path.components().next()? else {
            return None;
        };
        let Prefix::Disk(drive) = p.kind() else {
            return None;
        };
        if locations::protected_for_cleanup(path) {
            return None;
        }
        let root = super::super::checked_directory(path).ok()?;
        // FILE_TRAVERSE requests a filesystem handle without raw volume read access.
        let file = OpenOptions::new()
            .access_mode(FILE_TRAVERSE)
            .open(format!(r"\\.\{}:", drive as char))
            .ok()?;
        let mut info = USN_JOURNAL_DATA_V0::default();
        let mut n = 0;
        // SAFETY: synchronous call, live handle and correctly sized output.
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_QUERY_USN_JOURNAL,
                ptr::null(),
                0,
                ptr::from_mut(&mut info).cast(),
                size_of::<USN_JOURNAL_DATA_V0>() as u32,
                &mut n,
                ptr::null_mut(),
            )
        };
        (ok != 0 && n as usize == size_of::<USN_JOURNAL_DATA_V0>()).then_some((file, info, root))
    }

    pub(crate) fn capture(path: &Path) -> Option<String> {
        let (file, info, root) = volume(path)?;
        let mut c = Cursor {
            root,
            journal: info.UsnJournalID,
            start: info.NextUsn,
            ids: BTreeSet::new(),
        };
        // Probe read access before spending any time gathering file IDs.
        read(&file, &c, c.start, &mut vec![0; 65536])?;
        gather(path, &mut c)?;
        serde_json::to_string(&c).ok()
    }

    pub(crate) fn unchanged(path: &Path, raw: &str) -> bool {
        let Ok(c) = serde_json::from_str::<Cursor>(raw) else {
            return false;
        };
        let Some((file, info, root)) = volume(path) else {
            return false;
        };
        if root != c.root || c.ids.is_empty() || !continuous(&c, &info) {
            return false;
        }
        let mut pos = c.start;
        let mut buf = vec![0; 65536];
        // Limit replay to one MiB per checkout on a busy drive.
        for _ in 0..16 {
            if pos >= info.NextUsn {
                return true;
            }
            let Some(n) = read(&file, &c, pos, &mut buf) else {
                return false;
            };
            let Some(next) = advance(&c, pos, &buf[..n]) else {
                return false;
            };
            pos = next;
        }
        pos >= info.NextUsn
    }

    fn continuous(c: &Cursor, info: &USN_JOURNAL_DATA_V0) -> bool {
        c.journal == info.UsnJournalID
            && c.start >= info.FirstUsn.max(info.LowestValidUsn)
            && c.start <= info.NextUsn
    }

    fn read(file: &File, c: &Cursor, pos: i64, buf: &mut [u8]) -> Option<usize> {
        let request = READ_USN_JOURNAL_DATA_V1 {
            StartUsn: pos,
            ReasonMask: u32::MAX,
            UsnJournalID: c.journal,
            MinMajorVersion: 2,
            MaxMajorVersion: 2,
            ..Default::default()
        };
        let mut n = 0;
        // SAFETY: both buffers remain live and have the indicated byte sizes.
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                ptr::from_ref(&request).cast(),
                size_of::<READ_USN_JOURNAL_DATA_V1>() as u32,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut n,
                ptr::null_mut(),
            )
        };
        (ok != 0 && n >= 8 && n as usize <= buf.len()).then_some(n as usize)
    }

    fn advance(c: &Cursor, pos: i64, bytes: &[u8]) -> Option<i64> {
        let next = i64::from_le_bytes(bytes.get(..8)?.try_into().ok()?);
        if next <= pos {
            return None;
        }
        let mut rest = &bytes[8..];
        while !rest.is_empty() {
            let len = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
            if len < offset_of!(USN_RECORD_V2, FileName)
                || !len.is_multiple_of(8)
                || len > rest.len()
                || rest[4..8] != [2, 0, 0, 0]
            {
                return None;
            }
            for id in [&rest[8..16], &rest[16..24]] {
                if c.ids.contains(&u64::from_le_bytes(id.try_into().ok()?)) {
                    return None;
                }
            }
            rest = &rest[len..];
        }
        Some(next)
    }
    // Include file IDs as well as directory IDs. A hard link can be written
    // under another parent. Get IDs from listings without opening each file.
    fn gather(root: &Path, c: &mut Cursor) -> Option<()> {
        let mut stack = vec![root.to_owned()];
        let mut buf = vec![0u64; 8192];
        let mut remaining = 100_000usize;
        while let Some(path) = stack.pop() {
            if locations::protected_for_cleanup(&path) {
                return None;
            }
            let key = super::super::checked_directory(&path).ok()?;
            c.ids
                .insert(u64::from_str_radix(key.rsplit('-').next()?, 16).ok()?);
            let dir = OpenOptions::new()
                .access_mode(FILE_LIST_DIRECTORY)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&path)
                .ok()?;
            if !dir
                .metadata()
                .ok()
                .is_some_and(|m| m.is_dir() && !model::linked(&m))
            {
                return None;
            }
            loop {
                let size = std::mem::size_of_val(buf.as_slice());
                // SAFETY: initialized, aligned output buffer with matching size.
                if unsafe {
                    GetFileInformationByHandleEx(
                        dir.as_raw_handle(),
                        FileIdBothDirectoryInfo,
                        buf.as_mut_ptr().cast(),
                        size as u32,
                    )
                } == 0
                {
                    if std::io::Error::last_os_error().raw_os_error()
                        == Some(ERROR_NO_MORE_FILES as i32)
                    {
                        break;
                    }
                    return None;
                }
                let mut offset: usize = 0;
                loop {
                    remaining = remaining.checked_sub(1)?;
                    if offset + size_of::<FILE_ID_BOTH_DIR_INFO>() > size
                        || !offset.is_multiple_of(8)
                    {
                        return None;
                    }
                    // SAFETY: alignment and fixed header length checked above.
                    let item =
                        unsafe { &*buf.as_ptr().add(offset / 8).cast::<FILE_ID_BOTH_DIR_INFO>() };
                    let len = item.FileNameLength as usize;
                    let start = offset + offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
                    if !len.is_multiple_of(2) || len == 0 || start + len > size {
                        return None;
                    }
                    // SAFETY: the variable-length UTF-16 tail is in the buffer.
                    let name = unsafe {
                        std::slice::from_raw_parts(
                            buf.as_ptr().cast::<u16>().add(start / 2),
                            len / 2,
                        )
                    };
                    if name != [46] && name != [46, 46] {
                        let flags = item.FileAttributes;
                        if item.FileId == 0
                            || flags
                                & (FILE_ATTRIBUTE_OFFLINE
                                    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
                                    | FILE_ATTRIBUTE_RECALL_ON_OPEN
                                    | FILE_ATTRIBUTE_UNPINNED)
                                != 0
                        {
                            return None;
                        }
                        c.ids.insert(item.FileId as u64);
                        if flags & FILE_ATTRIBUTE_DIRECTORY != 0
                            && flags & FILE_ATTRIBUTE_REPARSE_POINT == 0
                        {
                            let name = OsString::from_wide(name);
                            if !matches!(Path::new(&name).components().collect::<Vec<_>>().as_slice(),[Component::Normal(n)] if *n==name)
                            {
                                return None;
                            }
                            stack.push(path.join(name));
                        }
                    }
                    if item.NextEntryOffset == 0 {
                        break;
                    }
                    offset += item.NextEntryOffset as usize;
                }
            }
        }
        Some(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn gaps_rollover_and_unreadable_records_require_refresh() {
            let c = Cursor {
                root: String::new(),
                journal: 10,
                start: 5,
                ids: [123].into(),
            };
            let mut info = USN_JOURNAL_DATA_V0 {
                UsnJournalID: 10,
                FirstUsn: 5,
                NextUsn: 42,
                ..Default::default()
            };
            assert!(continuous(&c, &info));
            info.FirstUsn = 6;
            assert!(!continuous(&c, &info));
            info.FirstUsn = 0;
            info.UsnJournalID += 1;
            assert!(!continuous(&c, &info));
            let mut data = [0u8; 72];
            data[0] = 42;
            data[8] = 64;
            data[12] = 2;
            data[16] = 90;
            data[24] = 91;
            assert_eq!(advance(&c, 5, &data), Some(42));
            assert_eq!(advance(&c, 42, &data), None);
            assert_eq!(advance(&c, 5, &data[..71]), None);
            data[24] = 123;
            assert_eq!(advance(&c, 5, &data), None);
            data[24] = 91;
            data[16] = 123;
            assert_eq!(advance(&c, 5, &data), None);
        }
        #[test]
        #[ignore = "manual timing on NTFS"]
        fn journal_speed() {
            let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
            let root = tmp.path();
            for i in 0..400 {
                let dir = root.join(format!("pkg{i}"));
                std::fs::create_dir(&dir).unwrap();
                for j in 0..100 {
                    std::fs::write(dir.join(format!("file{j}")), b"abcd").unwrap();
                }
            }
            let start = std::time::Instant::now();
            let Some(cursor) = capture(root) else {
                eprintln!("optional journal unavailable");
                return;
            };
            let elapsed = start.elapsed();
            let start = std::time::Instant::now();
            let hit = unchanged(root, &cursor);
            eprintln!(
                "40000 files capture {elapsed:?}, {} bytes, reuse {hit} in {:?}",
                cursor.len(),
                start.elapsed()
            );
            std::fs::write(root.join("pkg7/file9"), b"zz").unwrap();
            assert!(!unchanged(root, &cursor));
        }

        #[test]
        fn disposable_ntfs_probe() {
            let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
            let root = tmp.path();
            let dir = root.join("nested");
            std::fs::create_dir(&dir).unwrap();
            let file = dir.join("a");
            std::fs::write(&file, b"a").unwrap();
            assert!(!unchanged(root, "invalid"));
            let Some(cursor) = capture(root) else {
                eprintln!(
                    "optional journal unavailable (volume query available: {})",
                    volume(root).is_some()
                );
                return;
            };
            eprintln!(
                "journal capture available, unchanged hint {}",
                unchanged(root, &cursor)
            );
            std::fs::write(&file, b"bc").unwrap();
            assert!(!unchanged(root, &cursor));
            let outside = tmp.path().join("sibling");
            let project = tmp.path().join("linked_project");
            std::fs::create_dir(&project).unwrap();
            let shared = project.join("shared");
            std::fs::write(&shared, b"one").unwrap();
            std::fs::hard_link(&shared, &outside).unwrap();
            let Some(before) = capture(&project) else {
                return;
            };
            std::fs::write(&outside, b"two").unwrap();
            assert!(!unchanged(&project, &before));
        }
    }
}
