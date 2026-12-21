//! Windows location boundaries. Do not open a folder just to decide whether
//! it is protected. Callers additionally reject reparse points on every hop.
use std::{fs::Metadata, path::Path};

pub fn blocked(path: &Path) -> bool {
    test(path, Scope::Discovery)
}
pub fn sensitive(path: &Path) -> bool {
    test(path, Scope::Content)
}
pub fn inventory_only(path: &Path) -> bool {
    test(path, Scope::Sync)
}
/// Check both cleanup vetoes with one Windows volume lookup and policy read.
pub fn protected_for_cleanup(path: &Path) -> bool {
    test(path, Scope::Cleanup)
}
pub fn refresh() {
    #[cfg(windows)]
    win::refresh();
}
pub fn placeholder(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        win::cloud(meta.file_attributes())
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

#[derive(Clone, Copy)]
enum Scope {
    Discovery,
    Content,
    Sync,
    Cleanup,
    /// Content rules as Cleanup applies them inside a project: tool cache
    /// names (`.yarn`, `.gradle`, ...) there are the project's own
    /// regenerable data or package contents. The user's real caches are
    /// still caught by profile and configured-location rules (PA-I72).
    ProjectContent,
}
fn test(path: &Path, scope: Scope) -> bool {
    #[cfg(windows)]
    {
        win::test(path, scope)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, scope);
        false
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        collections::HashSet,
        env,
        ffi::OsString,
        os::windows::ffi::OsStringExt,
        path::{Component, PathBuf, Prefix},
        ptr,
        sync::{LazyLock, RwLock},
    };
    use windows_sys::{
        core::GUID,
        Win32::{
            Storage::FileSystem::*,
            System::{Com::CoTaskMemFree, Registry::*},
            UI::Shell::*,
        },
    };

    pub(super) fn cloud(flags: u32) -> bool {
        flags
            & (FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_UNPINNED)
            != 0
    }

    // Key by the native volume, not the drive letter. Reject SUBST, UNC,
    // device namespaces and mapped network drives before touching the tree.
    fn volume(letter: u8) -> Option<String> {
        let drive = [letter as u16, 58, 0];
        let mut buf = [0u16; 1024];
        // SAFETY: terminated drive name and writable buffer of the given size.
        let n = unsafe { QueryDosDeviceW(drive.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        let end = buf[..n as usize].iter().position(|v| *v == 0)?;
        let target = String::from_utf16(&buf[..end]).ok()?.to_uppercase();
        let number = target.strip_prefix(r"\DEVICE\HARDDISKVOLUME")?;
        (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(target)
    }

    fn key(path: &Path, resolve: impl Fn(u8) -> Option<String>) -> Option<String> {
        let mut parts = path.components();
        let Component::Prefix(prefix) = parts.next()? else {
            return None;
        };
        let Prefix::Disk(drive) = prefix.kind() else {
            return None;
        };
        if parts.next()? != Component::RootDir {
            return None;
        }
        let mut result = resolve(drive)?;
        for part in parts {
            let Component::Normal(name) = part else {
                return None;
            };
            let text = name.to_str()?;
            if text.ends_with([' ', '.'])
                || text.contains(':')
                || text
                    .as_bytes()
                    .windows(2)
                    .any(|s| s[0] == b'~' && s[1].is_ascii_digit())
            {
                return None;
            }
            result.push('/');
            result.push_str(&text.to_uppercase());
        }
        Some(result)
    }

    #[derive(Default)]
    struct Rules {
        profile: String,
        users: String,
        deny: HashSet<String>,
        sync: HashSet<String>,
    }

    fn beneath(path: &str, parent: &str) -> bool {
        path == parent
            || path
                .strip_prefix(parent)
                .is_some_and(|suffix| suffix.starts_with('/'))
    }

    impl Rules {
        fn matches(&self, path: &str, scope: Scope) -> bool {
            if matches!(scope, Scope::Cleanup) {
                return self.matches(path, Scope::ProjectContent)
                    || self.matches(path, Scope::Sync);
            }
            let Some((_, relative)) = path.split_once('/') else {
                return true;
            };
            let in_profile = beneath(path, &self.profile);
            let profile_relative = path
                .strip_prefix(&self.profile)
                .and_then(|p| p.strip_prefix('/'));
            if matches!(scope, Scope::Sync) {
                return self
                    .sync
                    .iter()
                    .any(|folder| beneath(path, folder) || beneath(folder, path))
                    || profile_relative.is_some_and(|p| {
                        let top = p.split('/').next().unwrap_or_default();
                        matches!(
                            top,
                            "ONEDRIVE" | "DROPBOX" | "ICLOUDDRIVE" | "GOOGLE DRIVE" | "BOX"
                        ) || top.starts_with("ONEDRIVE - ")
                            || top.starts_with("DROPBOX (")
                    });
            }
            let top = relative.split('/').next().unwrap_or_default();
            if beneath(&self.profile, path)
                || beneath(&self.users, path)
                || (!in_profile && (beneath(path, &self.users) || top == "USERS"))
                || matches!(
                    top,
                    "WINDOWS"
                        | "WINNT"
                        | "PROGRAM FILES"
                        | "PROGRAM FILES (X86)"
                        | "PROGRAMDATA"
                        | "WINDOWSAPPS"
                        | "WPSYSTEM"
                        | "SYSTEM VOLUME INFORMATION"
                        | "$RECYCLE.BIN"
                        | "RECOVERY"
                        | "BOOT"
                        | "EFI"
                        | "PERFLOGS"
                        | "DOCUMENTS AND SETTINGS"
                        | "TEMP"
                        | "TMP"
                        | "MSOCACHE"
                        | "$WINDOWS.~BT"
                        | "$WINDOWS.~WS"
                )
            {
                return true;
            }
            if profile_relative.is_some_and(|p| {
                matches!(
                    p.split('/').next(),
                    Some(
                        "APPDATA"
                            | "APPLICATION DATA"
                            | "LOCAL SETTINGS"
                            | ".CARGO"
                            | ".RUSTUP"
                            | ".CONFIG"
                            | ".DOCKER"
                            | ".ANDROID"
                            | ".VSCODE"
                            | ".GIT-CREDENTIALS"
                            | ".NETRC"
                            | ".SSH"
                            | ".GNUPG"
                            | ".NUGET"
                            | ".M2"
                            | ".GRADLE"
                            | ".CACHE"
                            | ".NPM"
                            | ".YARN"
                            | ".CONDA"
                            | ".DOTNET"
                    )
                )
            }) {
                return true;
            }
            let mut ancestor = path;
            while let Some((parent, component)) = ancestor.rsplit_once('/') {
                if self.deny.contains(ancestor)
                    || matches!(
                        component,
                        ".SSH"
                            | ".GNUPG"
                            | ".AWS"
                            | ".AZURE"
                            | ".KUBE"
                            | ".CREDENTIALS"
                            | ".SECRETS"
                    )
                    || !matches!(scope, Scope::ProjectContent)
                        && matches!(
                            component,
                            ".PNPM-STORE"
                                | ".NPM"
                                | ".YARN"
                                | ".RUSTUP"
                                | ".NUGET"
                                | ".GRADLE"
                                | ".M2"
                                | "CARGO_HOME"
                        )
                    || matches!(scope, Scope::Discovery)
                        && matches!(
                            component,
                            ".GIT"
                                | ".HG"
                                | ".SVN"
                                | "NODE_MODULES"
                                | "VENDOR"
                                | "TARGET"
                                | "BUILD"
                                | "DIST"
                                | "OUT"
                                | "COVERAGE"
                                | ".VENV"
                                | "VENV"
                                | ".NEXT"
                                | "__PYCACHE__"
                                | ".CACHE"
                                | ".IDEA"
                                | ".VS"
                                | ".PNPM"
                                | ".CARGO"
                        )
                {
                    return true;
                }
                ancestor = parent;
            }
            false
        }
    }

    fn known(id: &GUID) -> Option<PathBuf> {
        let mut raw = ptr::null_mut();
        // SAFETY: ask only for a path string. Never create or verify the folder.
        let status = unsafe {
            SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, ptr::null_mut(), &mut raw)
        };
        if raw.is_null() {
            return None;
        }
        // SAFETY: on success the shell owns a NUL-terminated UTF-16 buffer,
        // which we copy then release with its documented allocator.
        unsafe {
            let path = (status >= 0).then(|| {
                let mut n = 0;
                while *raw.add(n) != 0 {
                    n += 1
                }
                PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, n)))
            });
            CoTaskMemFree(raw.cast());
            path
        }
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: Key is only constructed from successfully opened handles.
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    impl Key {
        fn open(parent: HKEY, sub: &str) -> Option<Self> {
            let mut raw = ptr::null_mut();
            // SAFETY: live parent, NUL-terminated key name, writable output.
            let status = unsafe {
                RegOpenKeyExW(
                    parent,
                    wide(sub).as_ptr(),
                    0,
                    KEY_READ | KEY_WOW64_64KEY,
                    &mut raw,
                )
            };
            if status == 0 {
                Some(Self(raw))
            } else {
                None
            }
        }
        fn names(&self, values: bool) -> impl Iterator<Item = String> + '_ {
            (0..4096).map_while(move |i| {
                let mut buf = [0u16; 512];
                let mut len = buf.len() as u32;
                // SAFETY: live handle and writable name buffer. Optional fields omitted.
                let status = unsafe {
                    if values {
                        RegEnumValueW(
                            self.0,
                            i,
                            buf.as_mut_ptr(),
                            &mut len,
                            ptr::null(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                        )
                    } else {
                        RegEnumKeyExW(
                            self.0,
                            i,
                            buf.as_mut_ptr(),
                            &mut len,
                            ptr::null(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                        )
                    }
                };
                (status == 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
            })
        }
        fn path(&self, name: &str) -> Option<String> {
            let mut buf = vec![0u16; 32768];
            let mut len = (buf.len() * 2) as u32;
            // SAFETY: RegGetValueW receives the size in bytes and terminates strings.
            let status = unsafe {
                RegGetValueW(
                    self.0,
                    ptr::null(),
                    wide(name).as_ptr(),
                    RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                    ptr::null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut len,
                )
            };
            if status != 0 {
                return None;
            }
            let end = buf.iter().position(|c| *c == 0)?;
            key(Path::new(&OsString::from_wide(&buf[..end])), volume)
        }
    }

    fn load() -> Option<Rules> {
        let mut rules = Rules {
            profile: key(&known(&FOLDERID_Profile)?, volume)?,
            users: key(&known(&FOLDERID_UserProfiles)?, volume)?,
            ..Default::default()
        };
        for id in [
            FOLDERID_Windows,
            FOLDERID_ProgramFiles,
            FOLDERID_ProgramData,
            FOLDERID_LocalAppData,
        ] {
            rules.deny.insert(key(&known(&id)?, volume)?);
        }
        for id in [
            FOLDERID_ProgramFilesX86,
            FOLDERID_ProgramFilesX64,
            FOLDERID_System,
            FOLDERID_SystemX86,
            FOLDERID_LocalAppDataLow,
            FOLDERID_RoamingAppData,
            FOLDERID_InternetCache,
            FOLDERID_Public,
        ] {
            if let Some(p) = known(&id).and_then(|p| key(&p, volume)) {
                rules.deny.insert(p);
            }
        }
        if let Some(p) = known(&FOLDERID_OneDrive).and_then(|p| key(&p, volume)) {
            rules.sync.insert(p);
        }
        for name in [
            "TEMP",
            "TMP",
            "CARGO_HOME",
            "CARGO_TARGET_DIR",
            "NPM_CONFIG_CACHE",
            "PIP_CACHE_DIR",
            "PNPM_HOME",
            "YARN_CACHE_FOLDER",
            "GRADLE_USER_HOME",
            "RUSTUP_HOME",
            "NUGET_PACKAGES",
            "GOMODCACHE",
            "GOCACHE",
            "AZURE_CONFIG_DIR",
            "DOCKER_CONFIG",
            "GNUPGHOME",
            "PROJECTARIUM_HOME",
        ] {
            if let Some(p) = env::var_os(name).and_then(|p| key(Path::new(&p), volume)) {
                rules.deny.insert(p);
            }
        }
        // GOPATH may also contain source. Only the module stores are managed.
        if let Some(paths) = env::var_os("GOPATH") {
            for p in env::split_paths(&paths) {
                for store in ["pkg/mod", "pkg/sumdb"] {
                    if let Some(k) = key(&p.join(store), volume) {
                        rules.deny.insert(k);
                    }
                }
            }
        }
        if let Some(p) = key(&env::temp_dir(), volume) {
            rules.deny.insert(p);
        }
        for name in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
            if let Some(p) = env::var_os(name).and_then(|p| key(Path::new(&p), volume)) {
                rules.sync.insert(p);
            }
        }
        if let Some(base) = Key::open(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList",
        ) {
            for user in base.names(false) {
                if let Some(p) = Key::open(base.0, &user).and_then(|k| k.path("ProfileImagePath")) {
                    if p != rules.profile {
                        rules.deny.insert(p);
                    }
                }
            }
        }
        for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            if let Some(base) = Key::open(
                hive,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager",
            ) {
                for provider in base.names(false) {
                    if let Some(roots) = Key::open(base.0, &format!(r"{provider}\UserSyncRoots")) {
                        rules
                            .sync
                            .extend(roots.names(true).filter_map(|user| roots.path(&user)));
                    }
                }
            }
        }
        Some(rules)
    }

    static POLICY: LazyLock<RwLock<Option<Rules>>> = LazyLock::new(|| RwLock::new(load()));
    pub(super) fn refresh() {
        if let Ok(mut cache) = POLICY.write() {
            *cache = load()
        }
    }
    pub(super) fn test(path: &Path, scope: Scope) -> bool {
        let Some(p) = key(path, volume) else {
            return true;
        };
        POLICY
            .read()
            .map_or(true, |r| r.as_ref().is_none_or(|r| r.matches(&p, scope)))
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use Scope::*;
        // Synthetic drive aliases exercise physical keys without touching a drive.
        fn resolve(path: &str) -> String {
            key(Path::new(path), |drive| match drive {
                b'Q' | b'X' => Some("DISK1".into()),
                b'Z' => Some("DISK2".into()),
                _ => None,
            })
            .unwrap()
        }
        fn rules() -> Rules {
            Rules {
                profile: resolve("Q:/Profiles/Dev"),
                users: resolve("Q:/Profiles"),
                deny: [
                    "Q:/Managed/Apps",
                    "Z:/OS",
                    "Z:/UsersTemp",
                    "Q:/Profiles/Dev/LocalCache",
                    "Z:/OtherProfile",
                ]
                .map(resolve)
                .into(),
                sync: [resolve("Q:/Dev/ManagedCloud")].into(),
            }
        }
        #[test]
        fn protected_ancestors_and_aliases() {
            let rules = rules();
            for path in [
                "Q:/",
                "Q:/Profiles",
                "Q:/Profiles/Dev",
                "Q:/Profiles/DevSibling/projects",
                "Q:/Profiles/Dev/APPdata/repo",
                "Q:/Profiles/Dev/.ssh/repo",
                "Q:/Profiles/Dev/localcache/project",
                "X:/MANAGED/apps/child",
                "Z:/oS/code",
                "Z:/OtherProfile/code",
                "Z:/UsersTemp/nested/repo",
                "Q:/Program Files (x86)/Tools",
                "Q:/WindowsApps/cache",
                "Q:/$Recycle.Bin/test",
                "Z:/System Volume Information/data",
                "X:/Recovery/repo",
                "Q:/EFI/Boot",
                "Z:/Boot/backup",
            ] {
                let key = resolve(path);
                assert!(rules.matches(&key, Discovery), "{path}");
                assert!(rules.matches(&key, Content), "{path}");
            }
            for path in [
                "Q:/Profiles/Dev/Documents/code",
                "Q:/Profiles/Dev/Desktop/repo",
                "Q:/Profiles/Dev/Downloads/code",
                "Q:/Profiles/Dev/code/Windows",
                "Z:/OS-only",
                "X:/Managed/AppsV2",
            ] {
                assert!(!rules.matches(&resolve(path), Discovery), "{path}");
            }
        }
        #[test]
        fn action_inspection_can_still_examine_generated_trees() {
            let rules = rules();
            for sub in ["target", "node_modules", ".venv", "dist", "vendor", "build"] {
                let path = resolve(&format!("Q:/Dev/{sub}/subproject"));
                assert!(rules.matches(&path, Discovery));
                assert!(!rules.matches(&path, Content));
            }
        }
        #[test]
        fn paths_must_be_local_and_unambiguous() {
            for bad in [
                r"Q:relative",
                r"Q:\PROGRA~1\x",
                r"Q:\Data.\x",
                r"Q:\repo:stream",
                r"Q:\a\..\b",
                r"\\?\Q:\repo",
                r"\\server\share\repo",
            ] {
                assert!(key(Path::new(bad), |_| Some("V".into())).is_none(), "{bad}");
            }
            assert!(key(Path::new("Q:/repo"), |_| None).is_none());
        }
        #[test]
        fn sync_roots_are_inventory_only_and_placeholders_skip_reads() {
            let mut rules = rules();
            for folder in [
                "Q:/Dev/ManagedCloud/new",
                "X:/dev/managedcloud",
                "Q:/Profiles/Dev/OneDrive - Studio/work",
            ] {
                let p = resolve(folder);
                assert!(!rules.matches(&p, Discovery));
                assert!(rules.matches(&p, Sync));
            }
            let path = resolve("Q:/Dev/ManagedCloudCopy/new");
            assert!(!rules.matches(&path, Sync));
            rules.sync.insert(resolve("X:/Dev/ManagedCloudCopy"));
            assert!(rules.matches(&path, Sync));
            rules.deny.insert(resolve("X:/Dev/ManagedCloudCopy"));
            assert!(rules.matches(&path, Discovery));
            for flag in [
                FILE_ATTRIBUTE_OFFLINE,
                FILE_ATTRIBUTE_RECALL_ON_OPEN,
                FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
                FILE_ATTRIBUTE_UNPINNED,
            ] {
                assert!(cloud(FILE_ATTRIBUTE_DIRECTORY | flag));
            }
            assert!(!cloud(FILE_ATTRIBUTE_PINNED));
        }
    }
}
