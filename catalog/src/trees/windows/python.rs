use super::*;

const SITE: &str = "Lib/site-packages/";
const IGNORE: &str = "# Created by venv; see https://docs.python.org/3/library/venv.html\n*\n";

fn license(file: &str) -> bool {
    matches!(
        file,
        "LICENSE"
            | "LICENSE.txt"
            | "LICENSE.md"
            | "LICENSE.APACHE"
            | "LICENSE.BSD"
            | "COPYING"
            | "AUTHORS.txt"
    )
}

fn vendor(path: &str) -> bool {
    matches!(
        path,
        "README.rst"
            | "vendor.txt"
            | "certifi/cacert.pem"
            | "distlib/t32.exe"
            | "distlib/t64.exe"
            | "distlib/t64-arm.exe"
            | "distlib/w32.exe"
            | "distlib/w64.exe"
            | "distlib/w64-arm.exe"
    ) || path.split_once('/').is_some_and(|(_, file)| license(file))
}

fn pip_data(path: &str) -> bool {
    path.strip_prefix("pip/_vendor/").is_some_and(vendor)
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && !value.as_bytes()[0].is_ascii_digit()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// Distribution descriptions can contain arbitrary examples. Only accept an
// unambiguous value from the header block, before the first blank line.
fn unique_header<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut values = text
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix(prefix));
    let value = values.next()?;
    values.next().is_none().then_some(value)
}

// A launcher must be declared by this distribution and refer to its own
// verified Python module. Never resolve a RECORD path outside the inventory.
fn console_script(
    file: &str,
    name: &str,
    declarations: &str,
    modules: &BTreeMap<String, u32>,
) -> bool {
    let Some(command) = file.strip_suffix(".exe") else {
        return false;
    };
    if command.replace('-', "_") != name || !identifier(name) {
        return false;
    }
    let mut console = false;
    let mut found = false;
    for line in declarations.lines().map(str::trim) {
        if line.starts_with('[') {
            console = line == "[console_scripts]";
        } else if console {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.trim() != command {
                continue;
            }
            let Some((module, func)) = value.trim().split_once(':') else {
                return false;
            };
            if found
                || !identifier(func)
                || !module.split('.').all(identifier)
                || module.split('.').next() != Some(name)
            {
                return false;
            }
            let stem = module.replace('.', "/");
            found = modules.contains_key(&format!("{stem}.py"))
                || modules.contains_key(&format!("{stem}/__init__.py"));
            if !found {
                return false;
            }
        }
    }
    found
}

// Check only the bounded PE headers. Never load installed binaries.
fn pe_machine(body: &[u8], dll: bool) -> Option<&'static str> {
    if !body.starts_with(b"MZ") {
        return None;
    }
    let offset = u32::from_le_bytes(body.get(60..64)?.try_into().ok()?) as usize;
    if offset < 64 {
        return None;
    }
    let header = body.get(offset..)?.get(..26)?;
    let flags = u16::from_le_bytes([header[22], header[23]]);
    if !header.starts_with(b"PE\0\0") || flags & 2 == 0 || (flags & 0x2000 != 0) != dll {
        return None;
    }
    match (
        u16::from_le_bytes([header[4], header[5]]),
        u16::from_le_bytes([header[24], header[25]]),
    ) {
        (0x8664, 0x20b) => Some("win_amd64"),
        (0xaa64, 0x20b) => Some("win_arm64"),
        (0x14c, 0x10b) => Some("win32"),
        _ => None,
    }
}

fn stub(path: &str, name: &str) -> bool {
    let namespace = name
        .strip_suffix("_stubs")
        .map(|base| format!("{base}-stubs"));
    if let Some((dir, rest)) = path.split_once('/') {
        (dir == name || Some(dir) == namespace.as_deref())
            && (rest.ends_with(".pyi") || rest == "py.typed" || rest.ends_with("/py.typed"))
    } else {
        path.strip_suffix(".pyi") == Some(name)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Abi {
    Cpython,
    Stable,
}

fn extension(path: &str, name: &str, minor: u32) -> Option<Abi> {
    let (package, leaf) = path.rsplit_once('/').unwrap_or(("", path));
    let (module, tag) = leaf.split_once('.')?;
    let owner = if package.is_empty() {
        module
    } else {
        package.split('/').next()?
    };
    if !identifier(module)
        || owner != name
        || (!package.is_empty() && !package.split('/').all(identifier))
    {
        return None;
    }
    if matches!(tag, "pyd" | "abi3.pyd") {
        Some(Abi::Stable)
    } else {
        ["win_amd64", "win32", "win_arm64"]
            .iter()
            .any(|platform| tag == format!("cp3{minor}-{platform}.pyd"))
            .then_some(Abi::Cpython)
    }
}

// Windows stable-ABI extensions often have no ABI suffix. Require a
// compatible, unambiguous wheel tag and an independently checked PE header.
fn compatible_wheel(wheel: &str, abi: Abi, arch: &str, minor: u32) -> bool {
    if unique_header(wheel, "Root-Is-Purelib: ") != Some("false") {
        return false;
    }
    let mut tags = wheel
        .lines()
        .take_while(|l| !l.is_empty())
        .filter_map(|l| l.strip_prefix("Tag: "))
        .peekable();
    tags.peek().is_some()
        && tags.all(|tag| match abi {
            Abi::Cpython => tag == format!("cp3{minor}-cp3{minor}-{arch}"),
            Abi::Stable => {
                (2..=minor.min(14)).any(|floor| tag == format!("cp3{floor}-abi3-{arch}"))
            }
        })
}

// A conservative subset of normalized release, pre-release, post-release
// and development versions. METADATA must still match the directory exactly.
fn wheel_version(version: &str) -> bool {
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut base = version;
    for suffix in [".post", ".dev", "rc", "a", "b"] {
        if let Some((release, number)) = version.split_once(suffix) {
            if !numeric(number) {
                return false;
            }
            base = release;
            break;
        }
    }
    matches!(base.split('.').count(), 2..=4) && base.split('.').all(numeric)
}

fn record_digest(hash: &str, body: &[u8]) -> bool {
    let Some((algorithm, value)) = hash.split_once('=') else {
        return false;
    };
    match algorithm {
        "sha256" => base64(&Sha256::digest(body)) == value,
        "sha384" => base64(&sha2::Sha384::digest(body)) == value,
        "sha512" => base64(&sha2::Sha512::digest(body)) == value,
        _ => false,
    }
}

impl Layout {
    pub(super) fn venv(&mut self) -> Res<()> {
        let cfg = self.text("pyvenv.cfg")?;
        let mut fields = BTreeMap::new();
        for line in cfg.lines() {
            let (k, v) = line.split_once(" = ").ok_or(UNKNOWN)?;
            if !matches!(
                k,
                "home"
                    | "include-system-site-packages"
                    | "version"
                    | "executable"
                    | "command"
                    | "prompt"
            ) || fields.insert(k, v).is_some()
                || v.trim().is_empty()
            {
                return Err(UNKNOWN.into());
            }
        }
        let version = fields.get("version").ok_or(UNKNOWN)?;
        if !version.starts_with("3.")
            || !release(version)
            || !Path::new(fields.get("home").ok_or(UNKNOWN)?).is_absolute()
            || fields.get("include-system-site-packages") != Some(&"false")
        {
            return Err(UNKNOWN.into());
        }
        let minor = version
            .split('.')
            .nth(1)
            .ok_or(UNKNOWN)?
            .parse::<u32>()
            .map_err(err)?;
        if self.pending.contains(".gitignore")
            && (minor < 13 || self.text(".gitignore")?.replace("\r\n", "\n") != IGNORE)
        {
            return Err("Unexpected virtual environment .gitignore".into());
        }
        self.claim_dir("Lib/site-packages")?;
        self.claim_dir("Lib")?;
        if self.pending.contains("Include") {
            self.claim_dir("Include")?;
        }
        for path in ["Scripts/python.exe", "Scripts/pythonw.exe"] {
            if (path.ends_with("/python.exe") || self.pending.contains(path))
                && !self.claim(path, 4 * 1024 * 1024)?.starts_with(b"MZ")
            {
                return Err(UNKNOWN.into());
            }
        }
        for (name, marker) in [
            ("activate", "deactivate ()"),
            ("activate.bat", "_OLD_VIRTUAL_PATH"),
            ("activate.fish", "_OLD_VIRTUAL_PATH"),
            ("Activate.ps1", "VIRTUAL_ENV_DISABLE_PROMPT"),
            ("deactivate.bat", "_OLD_VIRTUAL_PATH"),
        ] {
            let path = format!("Scripts/{name}");
            if self.pending.contains(&path) {
                let script = self.text(&path)?;
                if !script.contains("VIRTUAL_ENV")
                    || !script.contains(marker)
                    || !script.contains("PATH")
                {
                    return Err(UNKNOWN.into());
                }
            }
        }
        let records: Vec<_> = self
            .pending
            .iter()
            .filter(|p| p.ends_with(".dist-info/RECORD"))
            .cloned()
            .collect();
        for path in records {
            self.wheel(&path, minor)?;
        }
        Ok(())
    }

    fn wheel(&mut self, path: &str, minor: u32) -> Res<()> {
        let dist = path
            .strip_prefix(SITE)
            .and_then(|s| s.strip_suffix(".dist-info/RECORD"))
            .ok_or(UNKNOWN)?;
        let (name, version) = dist.rsplit_once('-').ok_or(UNKNOWN)?;
        if !component(name) || !wheel_version(version) {
            return Err(UNKNOWN.into());
        }
        let mut installer = false;
        let mut metadata = false;
        let mut record = false;
        let mut sources = BTreeMap::new();
        let mut caches = BTreeMap::new();
        let mut launchers = Vec::new();
        let mut declarations = String::new();
        let mut wheel = String::new();
        let mut platform = None;
        let manifest = self.text(path)?;
        for row in manifest.lines() {
            let mut cols = row.split(',');
            let rel = cols.next().ok_or(UNKNOWN)?;
            let hash = cols.next().ok_or(UNKNOWN)?;
            let size = cols.next().ok_or(UNKNOWN)?;
            if cols.next().is_some() {
                return Err(UNKNOWN.into());
            }
            if let Some(file) = rel.strip_prefix("../../Scripts/") {
                if !component(file) || !file.ends_with(".exe") || launchers.len() >= 3 {
                    return Err(UNKNOWN.into());
                }
                launchers.push((file.to_owned(), hash.to_owned(), size.to_owned()));
                continue;
            }
            if !rel.split('/').all(component) {
                return Err(UNKNOWN.into());
            }
            let target = format!("{SITE}{rel}");
            if target == path && hash.is_empty() && size.is_empty() && !record {
                record = true;
                continue;
            }
            if rel.ends_with(".pyc") {
                if hash.is_empty() != size.is_empty()
                    || caches.insert(target, (hash, size)).is_some()
                {
                    return Err(UNKNOWN.into());
                }
                continue;
            }
            let abi = extension(rel, name, minor);
            let known = if let Some(meta) = rel.strip_prefix(&format!("{dist}.dist-info/")) {
                matches!(
                    meta,
                    "INSTALLER"
                        | "METADATA"
                        | "WHEEL"
                        | "REQUESTED"
                        | "entry_points.txt"
                        | "top_level.txt"
                ) || license(meta)
                    || meta.strip_prefix("licenses/").is_some_and(|file| {
                        license(file)
                            || (name == "pip"
                                && file.strip_prefix("src/pip/_vendor/").is_some_and(|p| {
                                    p.split_once('/').is_some_and(|(_, file)| license(file))
                                }))
                    })
            } else {
                rel == format!("{name}.py")
                    || (name == "pip" && pip_data(rel))
                    || (rel.starts_with(&format!("{name}/")) && rel.ends_with(".py"))
                    || stub(rel, name)
                    || abi.is_some()
            };
            if !known {
                return Err(UNKNOWN.into());
            }
            let body = self.record_member(&target, hash, size)?;
            if rel.ends_with(".py") {
                sources.insert(rel.to_owned(), body.len() as u32);
            } else if rel.ends_with(".pyd") {
                let abi = abi.ok_or(UNKNOWN)?;
                let arch = pe_machine(&body, true).ok_or("Invalid Windows extension module")?;
                if (abi == Abi::Cpython && !rel.ends_with(&format!("-{arch}.pyd")))
                    || platform.is_some_and(|prior| prior != (abi, arch))
                {
                    return Err("Inconsistent wheel architecture".into());
                }
                platform = Some((abi, arch));
            } else if rel.ends_with("/py.typed")
                && !matches!(body.as_slice(), b"" | b"partial\n" | b"partial\r\n")
            {
                return Err("Unrecognized type marker".into());
            }
            if rel == format!("{dist}.dist-info/INSTALLER") {
                installer = std::str::from_utf8(&body).map_err(err)?.trim() == "pip";
            } else if rel == format!("{dist}.dist-info/entry_points.txt") {
                declarations = String::from_utf8(body).map_err(err)?;
            } else if rel == format!("{dist}.dist-info/WHEEL") {
                wheel = String::from_utf8(body).map_err(err)?;
            } else if rel == format!("{dist}.dist-info/METADATA") {
                let doc = std::str::from_utf8(&body).map_err(err)?;
                metadata = unique_header(doc, "Name: ")
                    .is_some_and(|n| n.replace('-', "_").eq_ignore_ascii_case(name))
                    && unique_header(doc, "Version: ") == Some(version);
            }
        }
        if !record || !installer || !metadata {
            return Err(UNKNOWN.into());
        }
        if let Some((abi, arch)) = platform {
            if !compatible_wheel(&wheel, abi, arch, minor) {
                return Err("Missing matching Windows WHEEL tag".into());
            }
        }
        for (file, hash, size) in launchers {
            let pip = name == "pip"
                && sources.contains_key("pip/__init__.py")
                && (matches!(file.as_str(), "pip.exe" | "pip3.exe")
                    || file == format!("pip3.{minor}.exe"));
            if !pip && !console_script(&file, name, &declarations, &sources) {
                return Err("Unverified console launcher".into());
            }
            let body = self.record_member(&format!("Scripts/{file}"), &hash, &size)?;
            if !pip && pe_machine(&body, false).is_none() {
                return Err("Unrecognized console launcher".into());
            }
        }
        // Pip may list caches as unhashed entries. Imports can also create
        // unlisted caches. Require an independently verified source either way.
        for (source, len) in sources {
            let source = format!("{SITE}{source}");
            let (parent, filename) = source.rsplit_once('/').ok_or(UNKNOWN)?;
            let module = filename.strip_suffix(".py").ok_or(UNKNOWN)?;
            for optimization in ["", ".opt-1", ".opt-2"] {
                let target =
                    format!("{parent}/__pycache__/{module}.cpython-3{minor}{optimization}.pyc");
                let recorded = caches.remove(&target);
                if recorded.is_some() || self.pending.contains(&target) {
                    self.cache(&target, &source, minor, len, recorded)?;
                }
            }
        }
        if !caches.is_empty() {
            return Err("Unmatched bytecode in pip RECORD".into());
        }
        Ok(())
    }

    fn record_member(&mut self, target: &str, hash: &str, size: &str) -> Res<Vec<u8>> {
        let body = self.claim(target, 32 * 1024 * 1024)?;
        if size != body.len().to_string()
            || !record_digest(hash, &body)
            || (target.ends_with(".exe") && !body.starts_with(b"MZ"))
        {
            return Err(format!("Installed file differs from pip RECORD: {target}"));
        }
        Ok(body)
    }

    fn cache(
        &mut self,
        path: &str,
        source: &str,
        minor: u32,
        size: u32,
        recorded: Option<(&str, &str)>,
    ) -> Res<()> {
        // PEP 552 timestamp mode. Reject hash-based caches and unknown formats.
        let magic: u16 = match minor {
            9 => 3425,
            10 => 3439,
            11 => 3495,
            12 => 3531,
            13 => 3571,
            14 => 3627,
            _ => return Err(UNKNOWN.into()),
        };
        let modified = self
            .tree
            .entries
            .get(source)
            .ok_or(UNKNOWN)?
            .1
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(err)?
            .as_secs() as u32;
        let body = match recorded {
            None | Some(("", "")) => self.claim(path, 32 * 1024 * 1024)?,
            Some((hash, bytes)) => self.record_member(path, hash, bytes)?,
        };
        if body.len() < 32
            || body[..2] != magic.to_le_bytes()
            || body[2..8] != *b"\r\n\0\0\0\0"
            || body[8..12] != modified.to_le_bytes()
            || body[12..16] != size.to_le_bytes()
            || body[16] & 0x7f != b'c'
        {
            return Err(format!("Bytecode does not match installed source: {path}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: &str = "Lib/site-packages/pip-25.1.dist-info/RECORD";
    const CACHE: &str = "Lib/site-packages/pip/__pycache__/__init__.cpython-313.pyc";

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    // Only synthetic headers. None of the fixture files are executed.
    fn pe(dll: bool) -> Vec<u8> {
        let mut bytes = vec![0u8; 128];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 64;
        bytes[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        bytes[86] = 2;
        bytes[87] = if dll { 32 } else { 0 };
        bytes[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
        bytes
    }

    fn wheel(temp: &tempfile::TempDir, name: &str, extra: &[(&str, &[u8])]) {
        let dir = temp.path().join(".venv");
        let info = format!("{name}-1.2.dist-info");
        let mut record = String::new();
        let metadata = format!("Name: {name}\nVersion: 1.2\n");
        let items = [
            (format!("{info}/INSTALLER"), b"pip\n".as_slice()),
            (format!("{info}/METADATA"), metadata.as_bytes()),
        ];
        for (path, bytes) in items
            .iter()
            .map(|(p, b)| (p.as_str(), *b))
            .chain(extra.iter().copied())
        {
            let target = if let Some(script) = path.strip_prefix("../../Scripts/") {
                dir.join("Scripts").join(script)
            } else {
                dir.join(SITE).join(path)
            };
            write(&target, bytes);
            record.push_str(&format!(
                "{path},sha256={},{}\n",
                base64(&Sha256::digest(bytes)),
                bytes.len()
            ));
        }
        record.push_str(&format!("{info}/RECORD,,\n"));
        write(&dir.join(SITE).join(info).join("RECORD"), record.as_bytes());
    }

    #[test]
    fn stable_abi_needs_compatible_tags_and_hashed_owned_binary() {
        for module in ["calc.pyd", "calc/_core.abi3.pyd"] {
            let temp = fixture();
            let check = || snapshot(temp.path(), ".venv");
            let install = |tags: &str| {
                let metadata = format!("Wheel-Version: 1.0\nRoot-Is-Purelib: false\n{tags}\n");
                wheel(
                    &temp,
                    "calc",
                    &[
                        ("calc-1.2.dist-info/WHEEL", metadata.as_bytes()),
                        (module, &pe(true)),
                    ],
                );
            };
            for tags in [
                "Tag: cp314-abi3-win_amd64",
                "Tag: cp310-abi3-win_arm64",
                "Tag: cp310-abi3-win_amd64\nTag: cp39-abi3-win32",
                "Tag: cp313-cp313-win_amd64",
                "Tag: py3-none-any",
                "",
            ] {
                install(tags);
                assert!(check().is_err(), "{tags}");
            }
            install("Tag: cp38-abi3-win_amd64");
            check().unwrap();
            let path = temp.path().join(".venv").join(SITE).join(module);
            let mut changed = pe(true);
            changed[120] = 9;
            write(&path, &changed);
            assert!(check().is_err());
        }
    }

    #[test]
    fn pip_versions_and_strong_digests_require_consistent_records() {
        for version in [
            "1.2.0rc1",
            "2.1.post3",
            "2.0.dev0",
            "1.2.0.4",
            "3.1a1",
            "1.2b4",
        ] {
            assert!(wheel_version(version), "{version}");
        }
        for version in [
            "1..2",
            "1.2rc",
            "1.2dev0",
            "1.2.0-dev",
            "1.2.post-1",
            "1.2/post0",
        ] {
            assert!(!wheel_version(version), "{version}");
        }
        let temp = fixture();
        let site = temp.path().join(".venv").join(SITE);
        let info = site.join("demo-1.2.post3.dist-info");
        let metadata = "Name: demo\nVersion: 1.2.post3\n";
        write(&info.join("INSTALLER"), b"pip\n");
        write(&info.join("METADATA"), metadata.as_bytes());
        write(&site.join("demo.py"), b"pass\n");
        let record = format!(
            "demo-1.2.post3.dist-info/INSTALLER,sha384={},4\n\
             demo-1.2.post3.dist-info/METADATA,sha512={},{}\n\
             demo.py,sha512={},5\n\
             demo-1.2.post3.dist-info/RECORD,,\n",
            base64(&sha2::Sha384::digest(b"pip\n")),
            base64(&sha2::Sha512::digest(metadata)),
            metadata.len(),
            base64(&sha2::Sha512::digest(b"pass\n"))
        );
        let check = || snapshot(temp.path(), ".venv");
        write(&info.join("RECORD"), record.as_bytes());
        check().unwrap();
        for algo in ["md5", "sha1", "sha256", "sha384"] {
            write(
                &info.join("RECORD"),
                record.replace("sha512", algo).as_bytes(),
            );
            assert!(check().is_err());
        }
        write(&info.join("RECORD"), record.as_bytes());
        write(&site.join("demo.py"), b"edit\n");
        assert!(check().is_err());
    }

    #[test]
    fn extension_requires_matching_platform_abi_and_digest() {
        let temp = fixture();
        let check = || snapshot(temp.path(), ".venv");
        let module = "calc/_core.cp313-win_amd64.pyd";
        let valid = b"Root-Is-Purelib: false\nTag: cp313-cp313-win_amd64\n";
        let install = |wheel_info: &[u8], binary: &[u8]| {
            wheel(
                &temp,
                "calc",
                &[
                    ("calc-1.2.dist-info/WHEEL", wheel_info),
                    (module, binary),
                    ("calc/py.typed", b""),
                    ("calc/_core.pyi", b"pass\n"),
                ],
            )
        };
        install(
            b"Root-Is-Purelib: false\nTag: cp312-cp312-win_amd64\n",
            &pe(true),
        );
        assert!(check().is_err());
        install(
            b"Root-Is-Purelib: false\n\nTag: cp313-cp313-win_amd64\n",
            &pe(true),
        );
        assert!(check().is_err());
        let mut arm = pe(true);
        arm[68..70].copy_from_slice(&0xaa64u16.to_le_bytes());
        install(valid, &arm);
        assert!(check().is_err());
        install(valid, &pe(false));
        assert!(check().is_err());
        install(valid, &pe(true));
        check().unwrap();
        let mut edited = pe(true);
        edited[120] = 1;
        write(&temp.path().join(".venv").join(SITE).join(module), &edited);
        assert!(check().is_err());
    }

    #[test]
    fn console_script_requires_a_verified_module_and_exact_command() {
        let temp = fixture();
        let check = || snapshot(temp.path(), ".venv");
        let install = |entry: &str| {
            wheel(
                &temp,
                "demo_tool",
                &[
                    ("demo_tool-1.2.dist-info/entry_points.txt", entry.as_bytes()),
                    ("demo_tool/main.py", b"pass\n"),
                    ("../../Scripts/demo-tool.exe", &pe(false)),
                ],
            )
        };
        for declaration in [
            "[gui_scripts]\ndemo-tool=demo_tool.main:cli",
            "[console_scripts]\ndemo-tool=other:cli",
            "[console_scripts]\nother=demo_tool.main:cli",
            "[console_scripts]\ndemo-tool=demo_tool.missing:cli",
        ] {
            install(declaration);
            assert!(check().is_err());
        }
        install("[console_scripts]\ndemo-tool = demo_tool.main:cli\n");
        check().unwrap();
        write(
            &temp.path().join(".venv/Scripts/demo-tool.exe"),
            b"MZ edited",
        );
        assert!(check().is_err());
    }

    #[test]
    fn recognizes_owned_stubs_and_only_supported_optimized_caches() {
        let temp = fixture();
        let check = || snapshot(temp.path(), ".venv");
        let dir = temp.path().join(".venv");
        let install = |marker: &[u8]| {
            wheel(
                &temp,
                "demo_stubs",
                &[
                    ("demo-stubs/__init__.pyi", b"pass\n"),
                    ("demo-stubs/py.typed", marker),
                ],
            )
        };
        install(b"personal notes");
        assert!(check().is_err());
        install(b"partial\n");
        wheel(&temp, "unit", &[("unit.pyi", b"pass\n")]);
        let bytes = fs::read(dir.join(CACHE)).unwrap();
        for level in 1..=2 {
            write(
                &dir.join(CACHE.replace(".pyc", &format!(".opt-{level}.pyc"))),
                &bytes,
            );
        }
        check().unwrap();
        write(&dir.join(CACHE.replace(".pyc", ".opt-3.pyc")), &bytes);
        assert!(check().is_err());
    }

    fn fixture() -> tempfile::TempDir {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let dir = temp.path().join(".venv");
        write(&dir.join("Scripts/python.exe"), b"MZ test");
        write(&dir.join("Scripts/pythonw.exe"), b"MZ test");
        write(
            &dir.join("Scripts/activate.fish"),
            b"VIRTUAL_ENV _OLD_VIRTUAL_PATH",
        );
        fs::create_dir(dir.join("Include")).unwrap();
        write(
            &dir.join(".gitignore"),
            IGNORE.replace('\n', "\r\n").as_bytes(),
        );
        write(
            &dir.join("pyvenv.cfg"),
            b"home = C:\\Python313\ninclude-system-site-packages = false\nversion = 3.13.1\n",
        );
        let mut record = String::new();
        for (path, body) in [
            ("../../Scripts/pip.exe", "MZ launcher"),
            ("../../Scripts/pip3.exe", "MZ launcher"),
            ("../../Scripts/pip3.13.exe", "MZ launcher"),
            ("pip-25.1.dist-info/INSTALLER", "pip\n"),
            ("pip-25.1.dist-info/METADATA", "Name: pip\nVersion: 25.1\n"),
            ("pip-25.1.dist-info/REQUESTED", ""),
            (
                "pip-25.1.dist-info/licenses/src/pip/_vendor/demo/LICENSE",
                "fixture",
            ),
            ("pip/_vendor/distlib/t64.exe", "MZ fixture"),
            ("pip/_vendor/certifi/cacert.pem", "fixture"),
            ("pip/__init__.py", "pass\n"),
        ] {
            let target = if let Some(file) = path.strip_prefix("../../Scripts/") {
                dir.join("Scripts").join(file)
            } else {
                dir.join(SITE).join(path)
            };
            write(&target, body.as_bytes());
            record.push_str(&format!(
                "{path},sha256={},{}\r\n",
                base64(&Sha256::digest(body)),
                body.len()
            ));
        }
        let mut pyc = vec![0u8; 64];
        pyc[..4].copy_from_slice(b"\xf3\r\r\n");
        let source = dir.join(SITE).join("pip/__init__.py");
        let modified = fs::metadata(source)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as u32;
        pyc[8..12].copy_from_slice(&modified.to_le_bytes());
        pyc[12..16].copy_from_slice(&5u32.to_le_bytes());
        pyc[16] = 0xe3;
        write(&dir.join(CACHE), &pyc);
        record.push_str(
            "pip/__pycache__/__init__.cpython-313.pyc,,\r\npip-25.1.dist-info/RECORD,,\r\n",
        );
        write(&dir.join(RECORD), record.as_bytes());
        temp
    }

    #[test]
    fn recorded_cache_digest_and_source_header_must_both_match() {
        let temp = fixture();
        let dir = temp.path().join(".venv");
        let check = || snapshot(temp.path(), ".venv");
        let manifest = fs::read_to_string(dir.join(RECORD)).unwrap();
        let mut body = fs::read(dir.join(CACHE)).unwrap();
        let record = |data: &[u8]| {
            let row = format!(
                ".pyc,sha384={},{}",
                base64(&sha2::Sha384::digest(data)),
                data.len()
            );
            write(
                &dir.join(RECORD),
                manifest.replace(".pyc,,", &row).as_bytes(),
            );
        };
        record(&body);
        check().unwrap();
        body[60] ^= 1;
        write(&dir.join(CACHE), &body);
        assert!(check().is_err());
        body[12] ^= 1;
        write(&dir.join(CACHE), &body);
        record(&body);
        assert!(check().is_err());
    }

    #[test]
    fn pip_aliases_records_and_generated_caches_are_bound_to_their_sources() {
        let temp = fixture();
        let dir = temp.path().join(".venv");
        let check = || snapshot(temp.path(), ".venv");
        let before = check().unwrap();
        let record = fs::read_to_string(dir.join(RECORD)).unwrap();
        for (from, to) in [
            ("../../Scripts/pip.exe", "../../Scripts/python.exe"),
            ("../../Scripts/pip.exe", "../../../Scripts/pip.exe"),
            ("pip/__init__.py", "pip/missing.py"),
            ("pip/__pycache__/__init__", "pip/__pycache__/extra"),
        ] {
            fs::write(dir.join(RECORD), record.replace(from, to)).unwrap();
            assert!(check().is_err());
        }
        fs::write(
            dir.join(RECORD),
            record.replace("pip/__pycache__/__init__.cpython-313.pyc,,\r\n", ""),
        )
        .unwrap();
        check().unwrap();
        let cache = dir.join(CACHE);
        let mut body = fs::read(&cache).unwrap();
        body[12] ^= 1;
        fs::write(cache, body).unwrap();
        assert!(check().is_err());
        assert!(before.bytes > 0);
    }

    #[test]
    fn rejects_extra_files_edited_content_and_shared_files() {
        let temp = fixture();
        let dir = temp.path().join(".venv");
        let check = || snapshot(temp.path(), ".venv");
        check().unwrap();
        for path in [
            "Scripts/pip.exe",
            ".gitignore",
            "Lib/site-packages/pip/__init__.py",
        ] {
            let file = dir.join(path);
            let original = fs::read(&file).unwrap();
            let mut edited = original.clone();
            *edited.last_mut().unwrap() ^= 1;
            fs::write(&file, edited).unwrap();
            assert!(check().is_err());
            fs::write(&file, original).unwrap();
        }
        // Avoid reusing the source cache after updating its source timestamp.
        let other = fixture();
        let root = other.path();
        let extra = root.join(".venv/Lib/site-packages/pip/notes.py");
        fs::write(&extra, "personal").unwrap();
        assert!(snapshot(root, ".venv").is_err());
        fs::remove_file(extra).unwrap();
        snapshot(root, ".venv").unwrap();
        fs::hard_link(root.join(".venv/Scripts/pip.exe"), root.join("shared")).unwrap();
        assert!(snapshot(root, ".venv").is_err());
    }
}
