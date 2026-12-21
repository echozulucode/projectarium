//! Which programs have files open in a folder, so an archive that cannot
//! delete its project folder can say what to close (PA-I72). Uses the
//! Windows Restart Manager; it only asks, it never closes anything.
use std::path::Path;

/// Names of programs holding files under `dir`, at most a few thousand
/// files checked. Empty when none are found or the question fails.
pub fn holders(dir: &Path) -> Vec<String> {
    #[cfg(windows)]
    {
        windows_holders(dir)
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Vec::new()
    }
}

#[cfg(windows)]
fn windows_holders(dir: &Path) -> Vec<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::RestartManager::{
        RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
        RM_PROCESS_INFO,
    };
    const LIMIT: usize = 4000;
    let mut files: Vec<Vec<u16>> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(items) = std::fs::read_dir(&d) else {
            continue;
        };
        for item in items.flatten() {
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_dir() {
                stack.push(item.path());
            } else if kind.is_file() {
                files.push(item.path().as_os_str().encode_wide().chain([0]).collect());
            }
            if files.len() >= LIMIT {
                break;
            }
        }
        if files.len() >= LIMIT {
            break;
        }
    }
    if files.is_empty() {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut session = 0u32;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    // SAFETY: valid out pointers; the key buffer has the documented size.
    if unsafe { RmStartSession(&mut session, 0, key.as_mut_ptr()) } != 0 {
        return names;
    }
    let pointers: Vec<*const u16> = files.iter().map(|f| f.as_ptr()).collect();
    // SAFETY: every pointer is a terminated wide string that outlives the call.
    let registered = unsafe {
        RmRegisterResources(
            session,
            pointers.len() as u32,
            pointers.as_ptr(),
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
        )
    } == 0;
    if registered {
        let mut needed = 0u32;
        let mut count = 16u32;
        let mut reasons = 0u32;
        // SAFETY: RM_PROCESS_INFO is plain data; zeroed is a valid value.
        let mut infos: Vec<RM_PROCESS_INFO> = vec![unsafe { std::mem::zeroed() }; 16];
        // SAFETY: the buffer holds `count` entries.
        let status = unsafe {
            RmGetList(
                session,
                &mut needed,
                &mut count,
                infos.as_mut_ptr(),
                &mut reasons,
            )
        };
        if status == 0 {
            for info in &infos[..count as usize] {
                let end = info.strAppName.iter().position(|c| *c == 0).unwrap_or(256);
                let name = String::from_utf16_lossy(&info.strAppName[..end]);
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    // SAFETY: the session was started above.
    unsafe { RmEndSession(session) };
    names
}
