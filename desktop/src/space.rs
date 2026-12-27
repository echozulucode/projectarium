use std::path::Path;

#[derive(Clone, serde::Serialize)]
pub struct SpaceSample {
    pub drive: String,
    pub free: u64,
}

#[cfg(windows)]
pub fn sample(home: &Path) -> Option<SpaceSample> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    use std::ptr::null_mut;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }

    let Component::Prefix(prefix) = home.components().next()? else {
        return None;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return None;
    };
    let mut directory: Vec<u16> = home.as_os_str().encode_wide().collect();
    if !home.is_absolute() || directory.contains(&0) {
        return None;
    }
    directory.push(0);
    let mut free = 0;
    // The terminated directory and writable u64 live through this call.
    // Use the caller's available bytes to respect Windows storage quotas.
    let ok = unsafe { GetDiskFreeSpaceExW(directory.as_ptr(), &mut free, null_mut(), null_mut()) };
    (ok != 0).then(|| SpaceSample {
        drive: format!("{}:", char::from(letter).to_ascii_uppercase()),
        free,
    })
}

#[cfg(not(windows))]
pub fn sample(_home: &Path) -> Option<SpaceSample> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_relative_and_network_directories_without_querying_them() {
        for path in [
            "catalog",
            "C:catalog",
            r"\\server\share",
            "C:\\invalid\0path",
        ] {
            assert!(sample(Path::new(path)).is_none());
        }
    }
}
