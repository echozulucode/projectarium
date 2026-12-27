//! Handle-bound renames for files and separately verified artifact directories.
//! Checkout quarantine and return use a separate reviewed directory operation.
//! Never follow links, overwrite, copy or delete as a fallback.
use model::Res;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Stamp {
    pub(super) bytes: u64,
    #[cfg(windows)]
    details: nt::Details,
}

pub(super) struct Pinned {
    #[cfg(windows)]
    source: nt::Source,
}

#[cfg(windows)]
pub(super) fn move_checkout(
    source: &Path,
    destination: &Path,
    expected_id: &str,
    final_check: &dyn Fn() -> Res<()>,
) -> Res<()> {
    nt::move_checkout(source, destination, expected_id, final_check)
}
#[cfg(not(windows))]
pub(super) fn move_checkout(_: &Path, _: &Path, _: &str, _: &dyn Fn() -> Res<()>) -> Res<()> {
    Err("Checkout quarantine requires Windows NTFS".into())
}

#[cfg(not(windows))]
pub(super) fn stamp(_: &Path, _: &str) -> Res<Stamp> {
    Err("Requires local Windows NTFS".into())
}
#[cfg(not(windows))]
pub(super) fn pin(_: &Path, _: &str, _: &Stamp) -> Res<Pinned> {
    Err("Requires local Windows NTFS".into())
}
#[cfg(not(windows))]
impl Pinned {
    pub(super) fn quarantine(self, _: &Path) -> Res<()> {
        Err("Requires local Windows NTFS".into())
    }
}

#[cfg(windows)]
pub(super) fn stamp(root: &Path, relative: &str) -> Res<Stamp> {
    nt::Source::open(root, relative, false)?.snapshot()
}

#[cfg(windows)]
pub(super) fn pin(root: &Path, relative: &str, expected: &Stamp) -> Res<Pinned> {
    let source = nt::Source::open(root, relative, true)?;
    if &source.snapshot()? != expected {
        return Err("File or ancestor changed since review".into());
    }
    Ok(Pinned { source })
}

#[cfg(windows)]
impl Pinned {
    pub(super) fn quarantine(self, destination: &Path) -> Res<()> {
        self.source.rename(destination)
    }
}

impl Pinned {
    pub(super) fn delete(self) -> Res<u64> {
        #[cfg(windows)]
        {
            self.source.delete()
        }
        #[cfg(not(windows))]
        {
            Err("Requires Windows NTFS".into())
        }
    }
}

#[cfg(windows)]
pub(super) fn deletion_handle(path: &Path, directory: bool, links: u32) -> Res<std::fs::File> {
    nt::deletion_handle(path, directory, links)
}
#[cfg(windows)]
pub(super) fn dispose(file: std::fs::File) -> Res<u64> {
    nt::dispose(file)
}
/// Pin a member of a recognized disposable folder for deletion (R6.35).
#[cfg(windows)]
pub(super) fn unit_handle(path: &Path, directory: bool) -> Res<std::fs::File> {
    nt::unit_handle(path, directory)
}
/// Open a junction or symbolic link itself (never its target) for deletion.
/// Refuses cloud placeholders and any other kind of reparse point.
#[cfg(windows)]
pub(super) fn link_handle(path: &Path) -> Res<std::fs::File> {
    nt::link_handle(path)
}

#[cfg(windows)]
mod nt {
    use super::*;
    use std::{
        fs::File,
        mem::{offset_of, size_of},
        os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
        path::{Component, Prefix},
        ptr,
    };
    use windows_sys::Win32::{Storage::FileSystem::*, System::WindowsProgramming::DRIVE_FIXED};

    use windows_sys::{
        Wdk::Storage::FileSystem::{
            FileRenameInformation, NtSetInformationFile, FILE_RENAME_INFORMATION,
        },
        Win32::System::IO::IO_STATUS_BLOCK,
    };
    type Id = (u64, [u8; 16]);
    #[derive(Clone, Debug, PartialEq, Eq, Hash)]
    pub(super) struct Details {
        id: Id,
        parents: Vec<Id>,
        creation: i64,
        written: i64,
        change: i64,
        attributes: u32,
    }

    fn check(result: i32) -> Res<()> {
        if result == 0 {
            Err(format!(
                "Windows metadata or rename denied ({})",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(())
        }
    }

    // Each invocation couples the information class to the matching SDK struct.
    macro_rules! info {
        ($f:expr,$class:ident,$ty:ty) => {{
            let mut value = <$ty>::default();
            // SAFETY: live handle, aligned writable SDK structure of the specified size.
            check(unsafe {
                GetFileInformationByHandleEx(
                    $f.as_raw_handle(),
                    $class,
                    ptr::from_mut(&mut value).cast(),
                    size_of::<$ty>() as u32,
                )
            })?;
            value
        }};
    }

    // The caller holds the ancestor chain. Deny writers and renames until
    // disposition is set on the exact handle whose contents were checked.
    pub(super) fn deletion_handle(path: &Path, directory: bool, links: u32) -> Res<File> {
        let access = DELETE
            | if directory {
                FILE_LIST_DIRECTORY
            } else {
                FILE_GENERIC_READ
            };
        let f = open_checked(path, directory, access, FILE_SHARE_READ)?;
        let status = info!(f, FileStandardInfo, FILE_STANDARD_INFO);
        if !directory && (links == 0 || status.NumberOfLinks != links) {
            return Err("Shared output cannot be permanently deleted".into());
        }
        if directory {
            directory_streams(&f)?;
        } else {
            streams(&f)?;
        }
        Ok(f)
    }

    pub(super) fn link_handle(path: &Path) -> Res<File> {
        const MOUNT_POINT: u32 = 0xA000_0003;
        const SYMLINK: u32 = 0xA000_000C;
        let file = File::options()
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| format!("Cannot pin link ({e})"))?;
        let tag = info!(file, FileAttributeTagInfo, FILE_ATTRIBUTE_TAG_INFO);
        if tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
            || !matches!(tag.ReparseTag, MOUNT_POINT | SYMLINK)
            || tag.FileAttributes
                & (FILE_ATTRIBUTE_OFFLINE
                    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
                    | FILE_ATTRIBUTE_RECALL_ON_OPEN)
                != 0
        {
            return Err("Only junctions and symbolic links are removed as links".into());
        }
        Ok(file)
    }

    /// A member of a recognized disposable folder: opened for deletion and
    /// attributes only, never its data, so it is not read or scanned, and
    /// pinned against writers and renames until it is deleted (R6.35).
    pub(super) fn unit_handle(path: &Path, directory: bool) -> Res<File> {
        let access =
            DELETE | FILE_READ_ATTRIBUTES | if directory { FILE_LIST_DIRECTORY } else { 0 };
        let file = File::options()
            .access_mode(access)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| format!("Cannot pin local path ({e})"))?;
        verify(&file, directory)?;
        // Preserve the old disposable-tree preflight's protection of
        // alternate streams and unsupported members on this same handle.
        // FileStreamInfo only queries metadata, not file contents.
        let status = info!(&file, FileStandardInfo, FILE_STANDARD_INFO);
        let basic = info!(&file, FileBasicInfo, FILE_BASIC_INFO);
        if (!directory && status.NumberOfLinks == 0)
            || basic.FileAttributes
                & (FILE_ATTRIBUTE_SPARSE_FILE | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_COMPRESSED)
                != 0
        {
            return Err("Shared or unsupported archive file".into());
        }
        if directory {
            directory_streams(&file)?;
        } else {
            streams(&file)?;
        }
        Ok(file)
    }

    pub(super) fn dispose(file: File) -> Res<u64> {
        let status = info!(file, FileStandardInfo, FILE_STANDARD_INFO);
        // Count only file data allocation on the final link. Directory
        // overhead, resident data and concurrent drive traffic can differ.
        let allocation = if !status.Directory && status.NumberOfLinks == 1 {
            u64::try_from(status.AllocationSize).map_err(|_| "Unknown allocation")?
        } else {
            0
        };
        // Read-only files (packages and tools ship them) are deleted like
        // any other reviewed member, and the name goes at once even while a
        // scanner still holds the file, so its folder can follow (R6.35).
        let extended = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_FLAG_DELETE
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        };
        // SAFETY: live handle and matching Windows SDK type and length.
        // Windows refuses disposition of a nonempty directory.
        let done = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfoEx,
                ptr::from_ref(&extended).cast(),
                size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
            )
        } != 0;
        // Older Windows releases lack the extended form.
        let unsupported = || {
            matches!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(1 | 50 | 87) // invalid function, not supported, invalid parameter
            )
        };
        if !done && unsupported() {
            let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
            // SAFETY: as above, with the original SDK type.
            check(unsafe {
                SetFileInformationByHandle(
                    file.as_raw_handle(),
                    FileDispositionInfo,
                    ptr::from_ref(&disposition).cast(),
                    size_of::<FILE_DISPOSITION_INFO>() as u32,
                )
            })
            .map_err(|e| format!("Cannot delete verified output: {e}"))?;
        } else if !done {
            check(0).map_err(|e| format!("Cannot delete verified output: {e}"))?;
        }
        Ok(allocation)
    }

    fn id(f: &File) -> Res<Id> {
        let id = info!(f, FileIdInfo, FILE_ID_INFO);
        if id.VolumeSerialNumber == 0 || id.FileId.Identifier == [0; 16] {
            return Err("Unavailable NTFS identity".into());
        }
        Ok((id.VolumeSerialNumber, id.FileId.Identifier))
    }

    /// Only the default data stream, plus the markers Windows itself adds
    /// to downloaded files (`Zone.Identifier`, `SmartScreen`). Those hold
    /// where a file came from, not work, so they neither block cleanup nor
    /// archiving (PA-I72). Any other named stream stays protected.
    fn streams(f: &File) -> Res<()> {
        let mut buf = [0u64; 512];
        // SAFETY: aligned buffer for a FILE_STREAM_INFO chain. Overflow (very
        // many streams) fails the call and so fails closed.
        check(unsafe {
            GetFileInformationByHandleEx(
                f.as_raw_handle(),
                FileStreamInfo,
                buf.as_mut_ptr().cast(),
                size_of_val(&buf) as u32,
            )
        })?;
        let bytes = size_of_val(&buf);
        let base = buf.as_ptr().cast::<u8>();
        let name_at = offset_of!(FILE_STREAM_INFO, StreamName);
        let mut offset = 0usize;
        let mut default = false;
        loop {
            if offset + name_at > bytes {
                return Err("Alternate streams are protected".into());
            }
            // SAFETY: offset stays inside buf, which the call filled with a
            // chain of 8-byte aligned FILE_STREAM_INFO records.
            let header = unsafe { &*base.add(offset).cast::<FILE_STREAM_INFO>() };
            let len = header.StreamNameLength as usize;
            if !len.is_multiple_of(2) || offset + name_at + len > bytes {
                return Err("Alternate streams are protected".into());
            }
            // SAFETY: bounds checked above; u16 reads of the name.
            let name: Vec<u16> = (0..len / 2)
                .map(|i| unsafe {
                    base.add(offset + name_at + 2 * i)
                        .cast::<u16>()
                        .read_unaligned()
                })
                .collect();
            match String::from_utf16_lossy(&name).as_str() {
                "::$DATA" => default = true,
                n if n.eq_ignore_ascii_case(":Zone.Identifier:$DATA")
                    || n.eq_ignore_ascii_case(":SmartScreen:$DATA") => {}
                _ => return Err("Alternate streams are protected".into()),
            }
            if header.NextEntryOffset == 0 {
                break;
            }
            offset += header.NextEntryOffset as usize;
        }
        if default {
            Ok(())
        } else {
            Err("Alternate streams are protected".into())
        }
    }

    fn part(name: &str) -> bool {
        let base = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        !name.is_empty()
            && !name.ends_with([' ', '.'])
            && !name
                .chars()
                .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
            && !matches!(
                base.as_str(),
                "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
            )
            && !((base.starts_with("COM") || base.starts_with("LPT"))
                && base.chars().count() == 4
                && base.ends_with([
                    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
                ]))
            && !name.eq_ignore_ascii_case(".git")
    }

    fn open(path: &Path, directory: bool, action: bool, reading: bool) -> Res<File> {
        // Never share DELETE on pinned directories. Windows needs write sharing
        // on the receiving directory for the rename, even with a relative handle.
        let (access, share) = if directory {
            (
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | if action { FILE_SHARE_WRITE } else { 0 },
            )
        } else if reading {
            (FILE_GENERIC_READ, FILE_SHARE_READ)
        } else if action {
            (DELETE, 0)
        } else {
            (0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        };
        open_checked(path, directory, access, share)
    }

    fn open_checked(path: &Path, directory: bool, access: u32, share: u32) -> Res<File> {
        let file = File::options()
            .access_mode(access | FILE_READ_ATTRIBUTES)
            .share_mode(share)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| format!("Cannot pin local path ({e})"))?;
        verify(&file, directory)?;
        // Reject DOS short names, device aliases, and paths resolved through a remapped drive.
        let mut normalized = vec![0u16; 32768];
        // SAFETY: the handle is live and the buffer has the supplied length.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                normalized.as_mut_ptr(),
                normalized.len() as u32,
                0,
            )
        } as usize;
        let expected = path
            .to_str()
            .ok_or("Invalid filename encoding")?
            .replace('/', "\\");
        if n == 0
            || n >= normalized.len()
            || !String::from_utf16(&normalized[..n])
                .ok()
                .and_then(|s| {
                    s.strip_prefix(r"\\?\")
                        .map(|p| p.eq_ignore_ascii_case(&expected))
                })
                .unwrap_or(false)
        {
            return Err("Cannot verify normalized local path".into());
        }
        Ok(file)
    }

    fn verify(f: &File, directory: bool) -> Res<()> {
        let basic = info!(f, FileBasicInfo, FILE_BASIC_INFO);
        let status = info!(f, FileStandardInfo, FILE_STANDARD_INFO);
        if status.Directory != directory
            || status.DeletePending
            || basic.FileAttributes
                & (FILE_ATTRIBUTE_REPARSE_POINT
                    | FILE_ATTRIBUTE_OFFLINE
                    | FILE_ATTRIBUTE_DEVICE
                    | FILE_ATTRIBUTE_ENCRYPTED)
                != 0
        {
            return Err("Linked, offline or unsupported local path".into());
        }
        Ok(())
    }

    pub(super) struct Chain {
        handles: Vec<File>,
        ids: Vec<Id>,
    }

    impl Chain {
        pub(super) fn lock(parent: &Path, destination: bool) -> Res<Self> {
            Self::build(parent, destination, false)
        }
        pub(super) fn build(parent: &Path, destination: bool, archive: bool) -> Res<Self> {
            Self::sharing(parent, archive, destination.then_some(parent))
        }
        /// Pin `parent` and its ancestors. Only `receiving`, the folder a
        /// rename puts something into, is opened with write sharing.
        pub(super) fn sharing(parent: &Path, archive: bool, receiving: Option<&Path>) -> Res<Self> {
            if !parent.is_absolute()
                || !matches!(parent.components().next(),Some(Component::Prefix(pre)) if matches!(pre.kind(),Prefix::Disk(_)))
            {
                return Err("Only absolute local drive paths are supported".into());
            }
            let mut chain = Self {
                handles: Vec::new(),
                ids: Vec::new(),
            };
            for p in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
                if chain.handles.is_empty() {
                    let root: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
                    // SAFETY: root is a terminated drive root path.
                    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
                        return Err("Requires a local fixed drive".into());
                    }
                } else if !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|s| part(s) || archive && s == ".git")
                {
                    return Err("Ambiguous Windows directory component".into());
                }
                let handle = open(p, true, receiving == Some(p), false)?;
                if chain.handles.is_empty() {
                    let mut fs = [0u16; 32];
                    // SAFETY: optional output arguments are null, filesystem name has room for 32 code units.
                    check(unsafe {
                        GetVolumeInformationByHandleW(
                            handle.as_raw_handle(),
                            ptr::null_mut(),
                            0,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            fs.as_mut_ptr(),
                            fs.len() as u32,
                        )
                    })?;
                    if !fs.starts_with(&[78, 84, 70, 83, 0]) {
                        return Err("Requires NTFS".into());
                    }
                }
                let current = id(&handle)?;
                if chain.ids.first().is_some_and(|first| first.0 != current.0) {
                    return Err("Volume changed during traversal".into());
                }
                chain.ids.push(current);
                chain.handles.push(handle);
            }
            Ok(chain)
        }
    }

    // Archiving may read ordinary Git metadata, including read-only loose objects.
    // No delete access or write sharing. All ancestors stay pinned until open.
    pub(super) fn read_file(root: &Path, relative: &str) -> Res<File> {
        if !relative.split('/').all(|s| part(s) || s == ".git") {
            return Err("Unsafe archive path".into());
        }
        let path = root.join(relative);
        let _chain = Chain::build(path.parent().ok_or("No parent")?, false, true)?;
        let (file, links) = checked_member(&path, false)?;
        if links != 1 {
            return Err("Shared archive file".into());
        }
        Ok(file)
    }

    // Caller holds the ancestor chain (including the artifact boundary).
    pub(super) fn checked_member(path: &Path, directory: bool) -> Res<(File, u32)> {
        let f = open(path, directory, false, true)?;
        let status = info!(f, FileStandardInfo, FILE_STANDARD_INFO);
        let basic = info!(f, FileBasicInfo, FILE_BASIC_INFO);
        if (!directory && status.NumberOfLinks == 0)
            || basic.FileAttributes
                & (FILE_ATTRIBUTE_SPARSE_FILE | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_COMPRESSED)
                != 0
        {
            return Err("Shared or unsupported archive file".into());
        }
        if directory {
            directory_streams(&f)?;
        } else {
            streams(&f)?;
        }
        Ok((f, status.NumberOfLinks))
    }

    pub(super) fn archive_directory(path: &Path) -> Res<Chain> {
        let chain = Chain::build(path, false, true)?;
        directory_streams(chain.handles.last().ok_or("Missing directory")?)?;
        Ok(chain)
    }

    fn directory_streams(handle: &File) -> Res<()> {
        let mut buf = [0u64; 128];
        // SAFETY: live directory handle and aligned, zeroed stream info buffer.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle.as_raw_handle(),
                FileStreamInfo,
                buf.as_mut_ptr().cast(),
                size_of_val(&buf) as u32,
            )
        };
        if ok == 0 && std::io::Error::last_os_error().raw_os_error() != Some(38) || buf[0] != 0 {
            return Err("Directory has unsupported streams".into());
        }
        Ok(())
    }

    pub(super) struct Source {
        chain: Chain,
        root: Id,
        file: File,
        initial: Stamp,
    }

    fn describe(file: &File, chain: &Chain) -> Res<Stamp> {
        verify(file, false)?;
        let basic = info!(file, FileBasicInfo, FILE_BASIC_INFO);
        let status = info!(file, FileStandardInfo, FILE_STANDARD_INFO);
        let id = id(file)?;
        if status.NumberOfLinks != 1
            || status.EndOfFile < 0
            || basic.ChangeTime <= 0
            || id.0 != chain.ids[0].0
            || basic.FileAttributes
                & (FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_SPARSE_FILE | FILE_ATTRIBUTE_SYSTEM)
                != 0
        {
            return Err("Shared, protected or unsupported file metadata".into());
        }
        streams(file)?;
        Ok(Stamp {
            bytes: status.EndOfFile as u64,
            details: Details {
                id,
                parents: chain.ids.clone(),
                creation: basic.CreationTime,
                written: basic.LastWriteTime,
                change: basic.ChangeTime,
                attributes: basic.FileAttributes,
            },
        })
    }

    impl Source {
        pub(super) fn open(root: &Path, relative: &str, action: bool) -> Res<Self> {
            if root.parent().is_none() || !relative.split('/').all(part) {
                return Err("Unsafe relative file path".into());
            }
            let full = root.join(relative);
            let chain = Chain::lock(full.parent().ok_or("No file parent")?, false)?;
            let root = *chain
                .ids
                .get(root.ancestors().count() - 1)
                .ok_or("Missing checkout identity")?;
            let file = open(&full, false, action, false)?;
            let initial = describe(&file, &chain)?;
            Ok(Self {
                chain,
                root,
                file,
                initial,
            })
        }
        pub(super) fn snapshot(&self) -> Res<Stamp> {
            let now = describe(&self.file, &self.chain)?;
            if self.initial != now {
                return Err("File changed while pinned".into());
            }
            Ok(now)
        }

        pub(super) fn delete(self) -> Res<u64> {
            self.snapshot()?;
            dispose(self.file)
        }

        pub(super) fn rename(self, destination: &Path) -> Res<()> {
            let parent = destination.parent().ok_or("Missing quarantine directory")?;
            let name = destination
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| part(s))
                .ok_or("Invalid quarantine filename")?;
            let target = Chain::lock(parent, true)?;
            if target.ids.contains(&self.root) || target.ids[0] != self.chain.ids[0] {
                return Err("Quarantine must be outside the checkout on the same volume".into());
            }
            for h in target.handles.iter().chain(&self.chain.handles) {
                verify(h, true)?;
            }
            rename_relative(&self.file, &target, name, &|| self.snapshot().map(|_| ()))
        }
    }

    fn rename_relative(
        file: &File,
        target: &Chain,
        name: &str,
        final_check: &dyn Fn() -> Res<()>,
    ) -> Res<()> {
        let wide: Vec<u16> = name.encode_utf16().collect();
        if wide.len() > 255 {
            return Err("Quarantine filename too long".into());
        }
        let len = size_of::<FILE_RENAME_INFORMATION>() + wide.len() * 2;
        let mut data = vec![0u64; len.div_ceil(8)];
        let mut result = IO_STATUS_BLOCK::default();
        let p = data.as_mut_ptr().cast::<FILE_RENAME_INFORMATION>();
        // SAFETY: zeroed aligned storage covers the header and trailing UTF-16.
        // ReplaceIfExists remains false. Both handles and all ancestors remain
        // open through this synchronous call. A single relative leaf avoids reopening
        // the destination by drive letter or following a replaced parent.
        unsafe {
            (*p).RootDirectory = target
                .handles
                .last()
                .ok_or("No destination parent")?
                .as_raw_handle();
            (*p).FileNameLength = (wide.len() * 2) as u32;
            ptr::copy_nonoverlapping(
                wide.as_ptr(),
                data.as_mut_ptr()
                    .cast::<u8>()
                    .add(offset_of!(FILE_RENAME_INFORMATION, FileName))
                    .cast::<u16>(),
                wide.len(),
            );
        }
        final_check()?;
        // SAFETY: the pinned source, target, request and writable IO status
        // block remain live for the synchronous rename.
        let status = unsafe {
            NtSetInformationFile(
                file.as_raw_handle(),
                &mut result,
                p.cast(),
                len as u32,
                FileRenameInformation,
            )
        };
        if status != 0 {
            return Err(format!("Quarantine rename refused (NTSTATUS {status:#x})"));
        }
        Ok(())
    }

    fn leaf(path: &Path) -> Res<&str> {
        let text = path.to_str().ok_or("Unsupported checkout path encoding")?;
        if text
            .split(['/', '\\'])
            .skip(1)
            .any(|p| !part(p) || p.encode_utf16().count() > 255)
        {
            return Err("Ambiguous checkout path".into());
        }
        path.file_name()
            .and_then(|s| s.to_str())
            .filter(|s| part(s))
            .ok_or_else(|| "Missing checkout name".into())
    }

    pub(super) fn move_checkout(
        source: &Path,
        destination: &Path,
        expected_id: &str,
        final_check: &dyn Fn() -> Res<()>,
    ) -> Res<()> {
        leaf(source)?;
        let name = leaf(destination)?;
        let receiving = destination.parent().ok_or("Missing destination parent")?;
        // Moving a set-aside project back up into its own parent: that parent
        // is also an ancestor of the source and must allow the rename.
        let parents = Chain::sharing(
            source.parent().ok_or("Missing checkout parent")?,
            false,
            Some(receiving),
        )?;
        let target = Chain::lock(receiving, true)?;
        if parents.ids[0] != target.ids[0] {
            return Err("Checkout and destination must share a fixed NTFS volume".into());
        }
        let handle = open_checked(source, true, DELETE | FILE_LIST_DIRECTORY, FILE_SHARE_READ)?;
        let object = id(&handle)?;
        if object.0 != parents.ids[0].0 || target.ids.contains(&object) {
            return Err("Invalid checkout or nested destination".into());
        }
        // Compare the same NTFS identity format as model::identity, obtained
        // directly from the handle being renamed. Never accept a path fallback.
        let mut data = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the directory handle remains live and data is writable.
        check(unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut data) })?;
        let actual = format!(
            "w-{:08x}-{:08x}{:08x}",
            data.dwVolumeSerialNumber, data.nFileIndexHigh, data.nFileIndexLow
        );
        if (data.nFileIndexHigh | data.nFileIndexLow) == 0 || actual != expected_id {
            return Err("Checkout identity changed since review".into());
        }
        if data.dwFileAttributes
            & (FILE_ATTRIBUTE_SYSTEM
                | FILE_ATTRIBUTE_SPARSE_FILE
                | FILE_ATTRIBUTE_COMPRESSED
                | FILE_ATTRIBUTE_READONLY
                | FILE_ATTRIBUTE_UNPINNED
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0
        {
            return Err("Unsupported checkout directory attributes".into());
        }
        directory_streams(&handle)?;
        // Refuse even the same directory and case-only renames. The OS also
        // enforces non-replacement if a new entry appears after this probe.
        match destination.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err("Destination occupied or unavailable".into()),
        }
        for h in parents.handles.iter().chain(&target.handles) {
            verify(h, true)?;
            if model::locations::placeholder(&h.metadata().map_err(|e| e.to_string())?) {
                return Err("Cloud-managed parent directory".into());
            }
        }
        rename_relative(&handle, &target, name, final_check)
    }
}

#[cfg(windows)]
pub(super) fn checked_member(path: &Path, directory: bool) -> Res<(std::fs::File, u32)> {
    nt::checked_member(path, directory)
}
#[cfg(windows)]
pub(super) fn read_file(root: &Path, relative: &str) -> Res<std::fs::File> {
    nt::read_file(root, relative)
}
#[cfg(windows)]
pub(super) fn archive_directory(path: &Path) -> Res<impl Sized> {
    nt::archive_directory(path)
}

#[cfg(windows)]
pub(super) fn lock_directory(path: &Path) -> Res<impl Sized> {
    nt::Chain::lock(path, true)
}
#[cfg(not(windows))]
pub(super) fn lock_directory(_: &Path) -> Res<impl Sized> {
    Err::<(), _>("Requires local Windows NTFS".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{fs, os::windows::fs::OpenOptionsExt, path::PathBuf};
    const REL: &str = "build/café & data.bin";

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("Project");
        let quarantine = tmp.path().join("Quarantine");
        fs::create_dir_all(project.join("build")).unwrap();
        fs::create_dir(&quarantine).unwrap();
        fs::write(project.join(REL), b"fixture").unwrap();
        (tmp, project, quarantine.join("item-1"))
    }

    #[test]
    fn rename_retains_identity_while_pin_allows_metadata_checks() {
        let (_tmp, root, dest) = fixture();
        let before = stamp(&root, REL).unwrap();
        let source = root.join(REL);
        let id = model::identity(&source).unwrap();
        let guard = pin(&root, REL, &before).unwrap();
        assert_eq!(model::identity(&source).unwrap(), id);
        assert!(fs::symlink_metadata(&source).unwrap().is_file());
        assert_eq!(stamp(&root, REL).unwrap(), before);
        assert!(fs::rename(root.join("build"), root.join("replaced")).is_err());
        assert!(fs::write(&source, b"changed").is_err());
        let _home = lock_directory(dest.parent().unwrap().parent().unwrap()).unwrap();
        let _lock = lock_directory(dest.parent().unwrap()).unwrap();
        let _receipt = fs::File::options()
            .write(true)
            .create_new(true)
            .open(dest.with_file_name("receipt.jsonl"))
            .unwrap();
        assert!(fs::rename(dest.parent().unwrap(), root.join("substitute")).is_err());
        guard.quarantine(&dest).unwrap();
        assert!(!source.exists());
        assert!(root.join("build").is_dir());
        assert_eq!(model::identity(&dest).unwrap(), id);
        assert_eq!(fs::read(dest).unwrap(), b"fixture");
    }

    #[test]
    fn refuse_overwrite_or_target_under_root() {
        let (_tmp, root, dest) = fixture();
        fs::write(&dest, b"occupied").unwrap();
        let before = stamp(&root, REL).unwrap();
        for path in [&dest, &root.join("moved")] {
            assert!(pin(&root, REL, &before).unwrap().quarantine(path).is_err());
        }
        assert_eq!(fs::read(dest).unwrap(), b"occupied");
        assert_eq!(fs::read(root.join(REL)).unwrap(), b"fixture");
    }

    #[test]
    fn locked_or_replaced_file_is_untouched() {
        let (_tmp, root, _dest) = fixture();
        let before = stamp(&root, REL).unwrap();
        let src = root.join(REL);
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&src)
            .unwrap();
        assert!(pin(&root, REL, &before).is_err());
        drop(lock);
        fs::rename(&src, root.join("earlier")).unwrap();
        fs::write(&src, b"replace").unwrap();
        assert!(pin(&root, REL, &before).is_err());
        assert_eq!(fs::read(src).unwrap(), b"replace");
    }

    #[test]
    fn protected_names_streams_and_hard_links() {
        let (_tmp, root, _dest) = fixture();
        for bad in [
            "build",
            "../outside",
            "build//file",
            "build/./file",
            "NUL",
            "aux.txt",
            "a:b",
            "C:/other",
            "/outside",
            "build/.git/config",
            "build/trailing.",
        ] {
            assert!(stamp(&root, bad).is_err());
        }
        fs::write(root.join("other"), b"other").unwrap();
        fs::write(root.join("other:hidden"), b"stream").unwrap();
        assert!(stamp(&root, "other").is_err());
        fs::hard_link(root.join(REL), root.join("alias")).unwrap();
        assert!(stamp(&root, REL).is_err());
    }

    #[test]
    fn change_time_detects_rewrite_with_original_size_and_mtime() {
        let (_tmp, root, _dest) = fixture();
        let src = root.join(REL);
        let modified = fs::metadata(&src).unwrap().modified().unwrap();
        let before = stamp(&root, REL).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(&src, b"another").unwrap();
        fs::File::options()
            .write(true)
            .open(&src)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert!(pin(&root, REL, &before).is_err());
        assert_eq!(fs::read(src).unwrap(), b"another");
    }

    #[test]
    fn junction_on_either_side_is_blocked() {
        let (tmp, root, _dest) = fixture();
        // Fixed setup command runs solely in this disposable fixture.
        assert!(std::process::Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path 'redirect' -Target (Resolve-Path 'Project/build').Path -ErrorAction Stop | Out-Null"]).current_dir(tmp.path()).status().unwrap().success());
        let redirect = tmp.path().join("redirect");
        assert!(stamp(&redirect, "café & data.bin").is_err());
        let before = stamp(&root, REL).unwrap();
        assert!(pin(&root, REL, &before)
            .unwrap()
            .quarantine(&redirect.join("oops"))
            .is_err());
        assert_eq!(fs::read(root.join(REL)).unwrap(), b"fixture");
    }
}

#[cfg(windows)]
#[test]
fn archive_handles_allow_git_but_refuse_streams() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join(".git");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("config"), "ok").unwrap();
    let _guard = archive_directory(&root).unwrap();
    drop(read_file(temp.path(), ".git/config").unwrap());
    // PA-I72: the download marker Windows adds is not work.
    std::fs::write(
        root.join("config:Zone.Identifier"),
        "[ZoneTransfer]\r\nZoneId=3\r\n",
    )
    .unwrap();
    std::fs::write(root.join("config:SmartScreen"), "Anaheim").unwrap();
    drop(read_file(temp.path(), ".git/config").unwrap());
    std::fs::write(root.join("config:private"), "secret").unwrap();
    assert!(read_file(temp.path(), ".git/config").is_err());
}

#[cfg(all(test, windows))]
mod checkout_tests {
    use super::*;
    use std::{cell::Cell, fs, path::PathBuf};

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf, String) {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("Library").join("Orbit café");
        let destination = tmp.path().join("Quarantine").join("checkout");
        fs::create_dir_all(source.join(".git")).unwrap();
        fs::write(source.join(".git/HEAD"), b"fixture").unwrap();
        fs::write(source.join("personal.txt"), b"local").unwrap();
        fs::create_dir(destination.parent().unwrap()).unwrap();
        let id = model::identity(&source).unwrap();
        (tmp, source, destination, id)
    }

    #[test]
    fn whole_checkout_preserves_identity_and_metadata_in_both_directions() {
        let (_tmp, source, destination, id) = fixture();
        let _parent = lock_directory(source.parent().unwrap()).unwrap();
        let _target = lock_directory(destination.parent().unwrap()).unwrap();
        let invoked = Cell::new(false);
        move_checkout(&source, &destination, &id, &|| {
            assert_eq!(model::identity(&source)?, id);
            assert!(fs::symlink_metadata(&source).unwrap().is_dir());
            assert!(fs::rename(&source, source.with_file_name("replacement")).is_err());
            assert!(fs::rename(
                destination.parent().unwrap(),
                source.with_file_name("elsewhere")
            )
            .is_err());
            invoked.set(true);
            Ok(())
        })
        .unwrap();
        assert!(invoked.get());
        assert!(!source.exists());
        assert_eq!(fs::read(destination.join(".git/HEAD")).unwrap(), b"fixture");
        assert_eq!(model::identity(&destination).unwrap(), id);
        move_checkout(&destination, &source, &id, &|| Ok(())).unwrap();
        assert!(!destination.exists());
        assert_eq!(model::identity(&source).unwrap(), id);
        assert_eq!(fs::read(source.join("personal.txt")).unwrap(), b"local");
    }

    #[test]
    fn late_veto_and_destination_creation_leave_both_paths_intact() {
        let (_tmp, source, destination, id) = fixture();
        let result = move_checkout(&source, &destination, &id, &|| Err("keep marker".into()));
        assert_eq!(result.unwrap_err(), "keep marker");
        assert!(!destination.exists());
        assert!(move_checkout(&source, &destination, &id, &|| {
            fs::create_dir(&destination).unwrap();
            fs::write(destination.join("other"), b"existing").unwrap();
            Ok(())
        })
        .is_err());
        assert!(move_checkout(&source, &destination, &id, &|| panic!(
            "must fail before veto"
        ))
        .is_err());
        assert_eq!(model::identity(&source).unwrap(), id);
        assert_eq!(fs::read(destination.join("other")).unwrap(), b"existing");
    }

    #[test]
    fn identity_drift_stream_and_nested_target_refused() {
        let (_tmp, source, destination, id) = fixture();
        assert!(move_checkout(&source, &source.join("inside"), &id, &|| Ok(())).is_err());
        for name in ["NUL", "trailing.", "..", "unsafe:stream", ".git"] {
            assert!(
                move_checkout(&source, &destination.with_file_name(name), &id, &|| Ok(())).is_err()
            );
        }
        let previous = source.with_file_name("previous");
        fs::rename(&source, &previous).unwrap();
        fs::create_dir(&source).unwrap();
        assert!(move_checkout(&source, &destination, &id, &|| Ok(())).is_err());
        assert_eq!(model::identity(&previous).unwrap(), id);
        let alternate = previous.with_file_name("previous:private");
        fs::write(alternate, b"secret").unwrap();
        assert!(move_checkout(&previous, &destination, &id, &|| Ok(())).is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn locked_checkout_cannot_move() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
        let (_tmp, source, destination, id) = fixture();
        let _lock = fs::File::options()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .share_mode(0)
            .open(&source)
            .unwrap();
        assert!(move_checkout(&source, &destination, &id, &|| panic!("locked checkout")).is_err());
        assert!(!destination.exists());
        assert_eq!(fs::read(source.join("personal.txt")).unwrap(), b"local");
    }

    #[test]
    fn junction_as_source_or_parent_refused() {
        let (tmp, source, destination, id) = fixture();
        assert!(std::process::Command::new("powershell.exe")
            .args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path 'link' -Target (Resolve-Path 'Library').Path -ErrorAction Stop | Out-Null"])
            .current_dir(tmp.path()).status().unwrap().success());
        let link = tmp.path().join("link");
        let dir_id = model::identity(source.parent().unwrap()).unwrap();
        assert!(move_checkout(&link, &destination, &dir_id, &|| Ok(())).is_err());
        assert!(move_checkout(&link.join("Orbit café"), &destination, &id, &|| Ok(())).is_err());
        assert!(move_checkout(&source, &link.join("other"), &id, &|| Ok(())).is_err());
        assert_eq!(model::identity(&source).unwrap(), id);
        assert!(!destination.exists());
    }
}
