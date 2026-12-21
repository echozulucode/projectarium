use super::*;

const INVALID: &str = "Unrecognized Cargo output. Keep the entire target folder.";
const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55";
const INVOKED: &str = "This file has an mtime of when this was started.";
const BINARY_LIMIT: u64 = 128 * 1024 * 1024;
const MSVC_TARGET: &str = "x86_64-pc-windows-msvc";

fn require(ok: bool) -> Res<()> {
    ok.then_some(()).ok_or_else(|| INVALID.into())
}

fn crate_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn hex(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

fn digits(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn package(dir: &str) -> Res<&str> {
    let (name, hash) = dir.rsplit_once('-').ok_or(INVALID)?;
    require(crate_name(name) && hex(hash))?;
    Ok(hash)
}

fn diagnostic(text: &str) -> bool {
    !text.is_empty()
        && text.lines().all(|line| {
            serde_json::from_str::<Value>(line).is_ok_and(|v| {
                v["$message_type"] == "diagnostic"
                    && v["message"].is_string()
                    && matches!(
                        v["level"].as_str(),
                        Some("error" | "warning" | "note" | "help" | "failure-note" | "ice")
                    )
            })
        })
}

fn pe(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"MZ") || bytes.len() < 64 {
        return false;
    }
    let offset = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
    bytes
        .get(offset..)
        .is_some_and(|rest| rest.starts_with(b"PE\0\0"))
}

// Fingerprint names bind each crate and disambiguator to a single profile.
// The names in dep-info and compiler output are data, never paths to open.
#[derive(Default)]
struct Units {
    names: BTreeSet<String>,
    hashed: BTreeSet<String>,
    builds: BTreeSet<String>,
    outputs: BTreeSet<String>,
    bins: BTreeSet<String>,
    libraries: BTreeSet<String>,
    targeted: bool,
    integration: bool,
}

impl Units {
    fn dependencies(&mut self, path: &str, data: &str) -> Res<()> {
        let (dir, file) = path.rsplit_once('/').ok_or(INVALID)?;
        let stem = file.strip_suffix(".d").ok_or(INVALID)?;
        let mut first = true;
        for line in data.lines() {
            if !first && (line.is_empty() || line.ends_with(':') || line.starts_with("# env-dep:"))
            {
                continue;
            }
            let (output, inputs) = line.split_once(": ").ok_or(INVALID)?;
            let (base, ext) = output.rsplit_once('.').ok_or(INVALID)?;
            let name = base.rsplit('/').next().ok_or(INVALID)?;
            require(
                (name == stem || name == format!("lib{stem}"))
                    && matches!(ext, "d" | "exe" | "rlib" | "dll" | "rmeta" | "lib")
                    && (!first || inputs.contains(".rs")),
            )?;
            let relative = format!("{dir}/{name}.{ext}");
            require(output == relative || output.ends_with(&format!("/{relative}")))?;
            self.outputs.insert(relative);
            first = false;
        }
        require(!first)
    }

    fn emitted(&self, path: &str) -> bool {
        self.outputs.contains(path)
            || path.strip_suffix(".pdb").is_some_and(|base| {
                self.outputs.contains(&format!("{base}.exe"))
                    || self.outputs.contains(&format!("{base}.dll"))
            })
    }
}

impl Layout {
    fn fingerprint(&mut self, path: &str, dir: &str, file: &str, units: &mut Units) -> Res<()> {
        let hash = package(dir)?;
        if file == "invoked.timestamp" {
            return require(self.text(path)?.trim_end() == INVOKED);
        }
        let kind = file
            .strip_prefix("dep-")
            .or_else(|| file.strip_prefix("output-"))
            .or_else(|| file.strip_suffix(".json"))
            .unwrap_or(file);
        let name = if matches!(
            kind,
            "build-script-build-script-build" | "run-build-script-build-script-build"
        ) {
            units.builds.insert(dir.into());
            "build_script_build"
        } else {
            let unit = kind.strip_prefix("test-").unwrap_or(kind);
            let unit = unit
                .strip_prefix("integration-test-")
                .map_or_else(|| unit.split_once('-'), |s| Some(("integration", s)));
            let (kind, name) = unit.ok_or(INVALID)?;
            require(
                matches!(kind, "lib" | "bin" | "integration" | "example" | "bench")
                    && crate_name(name),
            )?;
            name
        };
        let stem = name.replace('-', "_");
        units.hashed.insert(format!("{stem}-{hash}"));
        units.names.insert(stem);
        if file.starts_with("output-") {
            require(diagnostic(&self.text(path)?))
        } else if file.starts_with("dep-") {
            let bytes = self.claim(path, 4 * 1024 * 1024)?;
            require(bytes.len() >= 10 && bytes.starts_with(&[1, 0, 0, 0, 255, 1]))
        } else if file.ends_with(".json") {
            let v: Value = serde_json::from_str(&self.text(path)?).map_err(|_| INVALID)?;
            require(
                v["rustc"].is_u64()
                    && v["target"].is_u64()
                    && v["profile"].is_u64()
                    && v["deps"].is_array()
                    && v["local"].is_array()
                    && v["rustflags"].is_array(),
            )?;
            if !kind.starts_with("run-build-") {
                let parent = path.rsplit_once('/').ok_or(INVALID)?.0;
                let dep = format!("{parent}/dep-{kind}");
                // Do not resolve any path supplied by a fingerprint. Match it
                // against the already pinned sibling in this exact profile.
                let paired = self.handles.contains_key(&dep)
                    && v["local"].as_array().is_some_and(|items| {
                        items.iter().any(|item| {
                            item["CheckDepInfo"]["dep_info"]
                                .as_str()
                                .is_some_and(|s| s.replace('\\', "/") == dep)
                        })
                    });
                if path.starts_with(MSVC_TARGET) {
                    require(paired && v["compile_kind"].as_u64().is_some_and(|id| id != 0))?;
                    units.targeted = true;
                }
                if paired && kind.starts_with("lib-") {
                    units.libraries.insert(name.replace('-', "_"));
                }
            }
            // Integration tests cause Cargo to publish the package binary
            // even without a separate top-level dependency record.
            if kind.starts_with("bin-") {
                units.bins.insert(name.into());
            }
            if kind.starts_with("test-integration-test-") || kind.starts_with("test-bench-") {
                units.integration = true;
            }
            Ok(())
        } else {
            let data = self.text(path)?;
            // Cargo truncates stale hashes before attempting a rebuild.
            require(data.is_empty() || hex(&data))
        }
    }

    fn incremental(
        &mut self,
        path: &str,
        dir: &str,
        session: &str,
        file: Option<&str>,
        units: &Units,
    ) -> Res<()> {
        let (name, salt) = dir.rsplit_once('-').ok_or(INVALID)?;
        require(units.names.contains(name) && digits(salt, 13))?;
        let mut parts = if file.is_none() {
            session.strip_suffix(".lock").ok_or(INVALID)?
        } else {
            session
        }
        .split('-');
        require(
            parts.next() == Some("s")
                && parts.next().is_some_and(|p| digits(p, 10))
                && parts.next().is_some_and(|p| digits(p, 7)),
        )?;
        let Some(file) = file else {
            require(parts.next().is_none())?;
            return self.claim(path, 0).map(drop);
        };
        let suffix = parts.next().ok_or(INVALID)?;
        require(parts.next().is_none() && (suffix == "working" || digits(suffix, 25)))?;
        let (base, _) = path.rsplit_once('/').ok_or(INVALID)?;
        let (session_base, _) = base.rsplit_once('-').ok_or(INVALID)?;
        require(self.handles.contains_key(&format!("{session_base}.lock")))?;
        let valid = match file {
            "dep-graph.bin" | "work-products.bin" | "query-cache.bin" | "dep-graph.part.bin" => {
                let bytes = self.claim(path, BINARY_LIMIT)?;
                bytes.starts_with(b"RSIC\0\0")
                    || (bytes.is_empty() && suffix == "working" && file == "dep-graph.part.bin")
            }
            "metadata.rmeta" => self.claim(path, BINARY_LIMIT)?.starts_with(b"rust\0\0"),
            "thin-lto-past-keys.bin" => self.text(path)?.lines().all(|line| {
                line.split_once(' ').is_some_and(|(object, key)| {
                    digits(object, 25)
                        && key.len() == 40
                        && key.bytes().all(|b| b.is_ascii_hexdigit())
                })
            }),
            _ if file
                .strip_suffix(".pre-lto.bc")
                .is_some_and(|n| digits(n, 25)) =>
            {
                self.claim(path, BINARY_LIMIT)?.starts_with(b"BC\xc0\xde")
            }
            _ if file.strip_suffix(".o").is_some_and(|n| digits(n, 25)) => {
                let bytes = self.claim(path, BINARY_LIMIT)?;
                bytes.len() > 20
                    && matches!(&bytes[..2], [0x64, 0x86] | [0x4c, 0x01] | [0x64, 0xaa])
            }
            _ => false,
        };
        require(valid)
    }

    fn artifact(&mut self, path: &str, file: &str, units: &mut Units) -> Res<()> {
        let (stem, ext) = file.rsplit_once('.').ok_or(INVALID)?;
        if matches!(ext, "exp" | "lib") {
            let name = stem.strip_suffix(".dll").unwrap_or(stem);
            require(units.libraries.contains(name))?;
            let bytes = self.claim(path, BINARY_LIMIT)?;
            return if stem.ends_with(".dll") {
                let expected = format!("{stem}\0");
                require(
                    bytes
                        .split_inclusive(|&b| b == 0)
                        .any(|chunk| chunk.ends_with(expected.as_bytes()))
                        && match ext {
                            "exp" => {
                                bytes.starts_with(&[0x64, 0x86])
                                    && bytes.get(20..26) == Some(b".edata")
                            }
                            _ => {
                                bytes.starts_with(b"!<arch>\n/")
                                    && bytes.windows(20).any(|w| w == b"__IMPORT_DESCRIPTOR_")
                            }
                        },
                )
            } else {
                require(ext == "lib" && bytes.starts_with(b"!<arch>\n/") && bytes.len() > 68)
            };
        }
        let bare = if matches!(ext, "rlib" | "rmeta" | "d") {
            stem.strip_prefix("lib").unwrap_or(stem)
        } else {
            stem
        };
        let known =
            |s: &str| units.names.contains(&s.replace('-', "_")) || units.hashed.contains(s);
        require(
            known(bare)
                || known(stem)
                || stem == "build-script-build" && units.names.contains("build_script_build"),
        )?;
        let valid = match ext {
            "d" => {
                let text = self.text(path)?.replace('\\', "/");
                return units.dependencies(path, &text);
            }
            "rlib" if stem.starts_with("lib") => {
                self.claim(path, BINARY_LIMIT)?.starts_with(b"!<arch>\n")
            }
            "rmeta" if stem.starts_with("lib") => {
                let bytes = self.claim(path, BINARY_LIMIT)?;
                bytes.is_empty() || bytes.starts_with(b"rust\0\0")
            }
            "exe" | "dll" => pe(&self.claim(path, BINARY_LIMIT)?),
            "pdb" => self
                .claim(path, BINARY_LIMIT)?
                .starts_with(b"Microsoft C/C++ MSF 7.00"),
            _ => false,
        };
        require(valid)
    }

    fn profile(&mut self, profile: &str) -> Res<bool> {
        // Earlier versions could quarantine the empty lock separately.
        let lock = format!("{profile}/.cargo-lock");
        let has_lock = self.pending.contains(&lock);
        if has_lock {
            self.claim(&lock, 0)?;
        }
        // Newer Cargo versions (seen in 1.97) add two more empty lock files.
        for name in [".cargo-artifact-lock", ".cargo-build-lock"] {
            let lock = format!("{profile}/{name}");
            if self.pending.contains(&lock) {
                self.claim(&lock, 0)?;
            }
        }
        let mut units = Units::default();
        let prefix = format!("{profile}/");
        let paths: Vec<_> = self
            .pending
            .iter()
            .filter(|p| p.starts_with(&prefix))
            .cloned()
            .collect();
        // Sorted traversal places .fingerprint before all compiled outputs.
        let mut binaries = vec![];
        for path in paths {
            let tail = &path[prefix.len()..];
            let parts: Vec<_> = tail.split('/').collect();
            if self.handles[&path].metadata().map_err(err)?.is_dir() {
                match parts.as_slice() {
                    [".fingerprint" | "build" | "incremental" | "examples" | "deps"] => {
                        self.claim_dir(&path)?
                    }
                    ["build", dir, "out"] if units.builds.contains(*dir) => {
                        self.claim_dir(&path)?
                    }
                    // Ancestors are claimed only when a child passes verification.
                    _ => (),
                }
                continue;
            }
            match parts.as_slice() {
                [".fingerprint", dir, file] => self.fingerprint(&path, dir, file, &mut units)?,
                ["incremental", dir, lock] => self.incremental(&path, dir, lock, None, &units)?,
                ["incremental", dir, session, file] => {
                    self.incremental(&path, dir, session, Some(file), &units)?
                }
                ["build", dir, file] if units.builds.contains(*dir) => match *file {
                    "output" => require(
                        self.text(&path)?
                            .lines()
                            .all(|line| line.starts_with("cargo:")),
                    )?,
                    "stderr" => {
                        self.claim(&path, 0)?;
                    }
                    "root-output" => require(
                        self.text(&path)?
                            .replace('\\', "/")
                            .ends_with(&format!("/{profile}/build/{dir}/out")),
                    )?,
                    "invoked.timestamp" => require(self.text(&path)?.trim_end() == INVOKED)?,
                    _ if file.starts_with("build_script_build")
                        || *file == "build-script-build.exe" =>
                    {
                        self.artifact(&path, file, &mut units)?;
                        if !file.ends_with(".d") {
                            binaries.push(path);
                        }
                    }
                    _ => return Err(INVALID.into()),
                },
                ["deps" | "examples", file] | [file] => {
                    self.artifact(&path, file, &mut units)?;
                    if !file.ends_with(".d") {
                        binaries.push(path);
                    }
                }
                _ => return Err(INVALID.into()),
            }
        }
        if profile.contains('/') {
            require(units.targeted && !units.outputs.is_empty())?;
        }
        if !has_lock {
            require(
                self.tree.entries.contains_key("CACHEDIR.TAG")
                    && !units.names.is_empty()
                    && !units.outputs.is_empty(),
            )?;
        }
        // Do not accept an unrelated binary with a plausible crate name.
        // Cargo may also publish a second name for a build-script executable.
        for path in binaries {
            let (dir, file) = path.rsplit_once('/').ok_or(INVALID)?;
            if file.ends_with(".exp")
                || file.ends_with(".lib")
                || (file.ends_with(".dll")
                    && units.libraries.contains(file.trim_end_matches(".dll")))
            {
                // Windows publishes a library under two names. Both must be
                // the same file, and rustc must have emitted the library.
                let peer = format!("{profile}/deps/{file}");
                let public = format!("{profile}/{file}");
                let emitted = if file.ends_with(".dll.exp") || file.ends_with(".dll.lib") {
                    peer.rsplit_once('.').ok_or(INVALID)?.0
                } else {
                    &peer
                };
                require(
                    (path == peer || path == public)
                        && units.emitted(emitted)
                        && self.handles.contains_key(emitted)
                        && self.tree.entries.get(&peer) == self.tree.entries.get(&public),
                )?;
                continue;
            }
            if dir == profile && (file.ends_with(".exe") || file.ends_with(".pdb")) {
                let peer = format!("{profile}/deps/{}", file.replace('-', "_"));
                require(
                    units.emitted(&peer)
                        && self
                            .tree
                            .entries
                            .get(&peer)
                            .is_some_and(|entry| entry.2 == self.tree.entries[&path].2),
                )?;
                if file.ends_with(".pdb") {
                    continue;
                }
                if units.integration
                    && file
                        .strip_suffix(".exe")
                        .is_some_and(|s| units.bins.contains(s))
                    && self.tree.entries[&peer].0 == self.tree.entries[&path].0
                {
                    // Missing top-level .d is allowed only for a second
                    // name of the exact emitted executable inside target.
                    continue;
                }
            }
            if !units.emitted(&path) {
                let hash = package(dir.rsplit('/').next().ok_or(INVALID)?)?;
                let ext = match file {
                    "build-script-build.exe" => "exe",
                    "build_script_build.pdb" => "pdb",
                    _ => return Err(INVALID.into()),
                };
                let peer = format!("{dir}/build_script_build-{hash}.{ext}");
                require(
                    units.emitted(&peer)
                        && self
                            .tree
                            .entries
                            .get(&peer)
                            .is_some_and(|entry| entry.2 == self.tree.entries[&path].2),
                )?;
            }
        }
        Ok(units.integration)
    }

    fn cargo_tag(&mut self, path: &str) -> Res<()> {
        let tag = self.text(path)?;
        let mut lines = tag.lines();
        require(lines.next() == Some(TAG) && lines.all(|l| l.starts_with('#') || l.is_empty()))
    }

    pub(super) fn cargo(&mut self) -> Res<()> {
        if self.pending.contains("CACHEDIR.TAG") {
            self.cargo_tag("CACHEDIR.TAG")?;
        }
        if self.pending.contains(".rustc_info.json") {
            let v: Value =
                serde_json::from_str(&self.text(".rustc_info.json")?).map_err(|_| INVALID)?;
            require(
                v["rustc_fingerprint"].is_u64()
                    && v["outputs"].is_object()
                    && v["successes"].is_object()
                    && v.as_object().is_some_and(|m| m.len() == 3),
            )?;
        }
        let mut found = false;
        let mut integration = false;
        for profile in ["debug", "release"] {
            if self.pending.contains(profile) {
                integration |= self.profile(profile)?;
                found = true;
            }
        }
        if self.pending.contains(MSVC_TARGET) {
            require(self.handles.contains_key("CACHEDIR.TAG"))?;
            self.cargo_tag(&format!("{MSVC_TARGET}/CACHEDIR.TAG"))?;
            let mut targeted = false;
            for profile in ["debug", "release"] {
                let nested = format!("{MSVC_TARGET}/{profile}");
                if self.pending.contains(&nested) {
                    require(self.handles.contains_key(profile))?;
                    integration |= self.profile(&nested)?;
                    targeted = true;
                }
            }
            require(targeted)?;
        }
        // CARGO_TARGET_TMPDIR belongs to the integration/benchmark harness.
        // Never claim any content left there by tests.
        if integration && self.pending.contains("tmp") {
            self.claim_dir("tmp")?;
        }
        require(found && self.pending.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_compile_requires_explained_output_and_no_unknown_members() {
        let temp = tempfile::tempdir_in(fixture_base()).unwrap();
        let root = temp.path();
        let target = root.join("target");
        let debug = target.join("debug");
        let finger = debug.join(".fingerprint/sample-123456789abcdef0");
        let incremental = debug.join("incremental/sample-2scsx2uyrwl3i");
        let working = incremental.join("s-hp7e3coelx-0xo9kc4-working");
        fs::create_dir_all(&finger).unwrap();
        fs::create_dir_all(&working).unwrap();
        fs::create_dir(debug.join("deps")).unwrap();
        fs::write(debug.join(".cargo-lock"), []).unwrap();
        fs::write(incremental.join("s-hp7e3coelx-0xo9kc4.lock"), []).unwrap();
        fs::write(finger.join("invoked.timestamp"), INVOKED).unwrap();
        let diagnostic = finger.join("output-bin-sample");
        fs::write(
            &diagnostic,
            r#"{"$message_type":"diagnostic","message":"failed","level":"error"}"#,
        )
        .unwrap();
        fs::write(
            debug.join("deps/sample.d"),
            "target/debug/deps/sample.d: src/main.rs\n",
        )
        .unwrap();
        let graph = working.join("dep-graph.part.bin");
        fs::write(&graph, b"RSIC\0\0fixture").unwrap();
        let tag = target.join("CACHEDIR.TAG");
        fs::write(&tag, TAG).unwrap();
        let check = || inspect(root, "target");
        check().unwrap();
        fs::remove_file(debug.join(".cargo-lock")).unwrap();
        check().unwrap();
        for p in [
            tag,
            graph,
            diagnostic,
            debug.join("deps/sample.d"),
            finger.join("invoked.timestamp"),
        ] {
            let original = fs::read(&p).unwrap();
            fs::write(&p, "project notes").unwrap();
            assert!(check().is_err());
            fs::write(&p, original).unwrap();
        }
        for p in [
            target.join("personal.txt"),
            debug.join("deps/notes.rs"),
            working.join("notes.bin"),
            finger.join("secret.json"),
            debug.join("deps/libunrelated-123456789abcdef0.rlib"),
        ] {
            fs::write(&p, b"!<arch>\nfixture").unwrap();
            assert!(check().is_err());
            fs::remove_file(p).unwrap();
        }
        check().unwrap();
        fs::hard_link(working.join("dep-graph.part.bin"), root.join("shared")).unwrap();
        assert!(check().is_err());
    }

    fn crate_fixture(temp: &tempfile::TempDir) -> PathBuf {
        let root = temp.path().join("test crate");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname='sample-app'\nversion='0.1.0'\nedition='2021'\n",
        )
        .unwrap();
        root
    }

    fn cargo(root: &Path, args: &[&str]) -> bool {
        let mut cmd = std::process::Command::new(env!("CARGO"));
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy().to_ascii_uppercase();
            if name.starts_with("CARGO_") || name.starts_with("RUSTC") || name == "RUSTFLAGS" {
                cmd.env_remove(key);
            }
        }
        cmd.current_dir(root)
            .args(args)
            .args(["--offline", "--quiet"])
            .env("CARGO_HOME", root.parent().unwrap().join("cache"))
            .env("CARGO_TARGET_DIR", root.join("target"))
            .env("CARGO_INCREMENTAL", "1");
        cmd.output().unwrap().status.success()
    }

    #[test]
    fn check_and_compile_tests_examples_and_benches_without_running_them() {
        let temp = tempfile::tempdir_in(fixture_base()).unwrap();
        let root = crate_fixture(&temp);
        for subdir in ["tests", "benches", "examples"] {
            fs::create_dir(root.join(subdir)).unwrap();
        }
        for path in ["src/main.rs", "examples/show-case.rs"] {
            fs::write(root.join(path), "fn main() {}").unwrap();
        }
        for path in ["tests/check-output.rs", "benches/measure-speed.rs"] {
            fs::write(root.join(path), "#[test] fn example() {}").unwrap();
        }
        let check = || inspect(&root, "target");
        assert!(cargo(&root, &["check", "--all-targets"]));
        let metadata = check().unwrap();
        assert!(metadata.entries.keys().any(|path| path
            .starts_with("debug/examples/libshow_case-")
            && path.ends_with(".rmeta")));
        assert!(cargo(&root, &["test", "--no-run", "--all-targets"]));
        let tests = check().unwrap();
        for stem in ["check_output", "measure_speed"] {
            assert!(tests
                .entries
                .keys()
                .any(|path| path.starts_with(&format!("debug/deps/{stem}-"))
                    && path.ends_with(".exe")));
        }
        assert!(cargo(&root, &["build", "--examples"]));
        let examples = check().unwrap();
        assert!(examples
            .entries
            .contains_key("debug/examples/show-case.exe"));
        let note = root.join("target/tmp/notes.txt");
        fs::write(&note, "personal work").unwrap();
        assert!(check().is_err());
        fs::remove_file(&note).unwrap();
        check().unwrap();
        // A copied file with identical bytes is not the original hard link.
        let exe = root.join("target/debug/sample-app.exe");
        assert!(!exe.with_extension("d").exists());
        fs::remove_file(&exe).unwrap();
        fs::copy(root.join("target/debug/deps/sample_app.exe"), &exe).unwrap();
        assert!(check().is_err());
    }

    #[test]
    #[cfg(all(target_arch = "x86_64", target_env = "msvc"))]
    fn explicit_msvc_workspace_target_requires_matching_fingerprints_and_linked_outputs() {
        let tmp = tempfile::tempdir_in(fixture_base()).unwrap();
        let root = tmp.path().join("local workspace");
        for member in ["app", "core"] {
            fs::create_dir_all(root.join(member).join("src")).unwrap();
        }
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers=['app','core']\nresolver='2'\n",
        )
        .unwrap();
        fs::write(root.join("app/Cargo.toml"),
            "[package]\nname='test-app'\nversion='0.1.0'\nedition='2021'\n[dependencies]\ntest-core={path='../core'}\n").unwrap();
        fs::write(
            root.join("app/src/main.rs"),
            "fn main(){test_core::example();}",
        )
        .unwrap();
        fs::write(root.join("core/Cargo.toml"),
            "[package]\nname='test-core'\nversion='0.1.0'\nedition='2021'\n[lib]\ncrate-type=['rlib','staticlib','cdylib']\n").unwrap();
        fs::write(
            root.join("core/src/lib.rs"),
            r#"#[no_mangle] pub extern "C" fn example(){}"#,
        )
        .unwrap();
        let check = || inspect(&root, "target");
        assert!(cargo(
            &root,
            &["check", "--workspace", "--target", MSVC_TARGET]
        ));
        check().unwrap();
        assert!(cargo(
            &root,
            &["build", "--workspace", "--release", "--target", MSVC_TARGET]
        ));
        let built = check().unwrap();
        let triple = root.join("target").join(MSVC_TARGET);
        let release = triple.join("release");
        for ext in ["dll", "dll.exp", "dll.lib", "lib"] {
            assert!(built
                .entries
                .contains_key(&format!("{MSVC_TARGET}/release/test_core.{ext}")));
        }
        let tag = triple.join("CACHEDIR.TAG");
        let saved = fs::read(&tag).unwrap();
        fs::write(&tag, "not a cache").unwrap();
        assert!(check().is_err());
        fs::write(&tag, saved).unwrap();
        let fp = built
            .entries
            .keys()
            .find(|p| {
                p.starts_with(&format!("{MSVC_TARGET}/release/.fingerprint/"))
                    && p.ends_with("/bin-test-app.json")
            })
            .unwrap();
        let fp = root.join("target").join(fp);
        let saved = fs::read_to_string(&fp).unwrap();
        fs::write(&fp, saved.replace(MSVC_TARGET, "other-target")).unwrap();
        assert!(check().is_err());
        fs::write(&fp, saved).unwrap();
        let extra = release.join("personal.lib");
        fs::copy(release.join("test_core.lib"), &extra).unwrap();
        assert!(check().is_err());
        fs::remove_file(extra).unwrap();
        check().unwrap();
        // A copied DLL sidecar cannot stand in for the published link.
        let alias = release.join("test_core.dll.lib");
        fs::remove_file(&alias).unwrap();
        fs::copy(release.join("deps/test_core.dll.lib"), alias).unwrap();
        assert!(check().is_err());
    }

    #[test]
    fn real_offline_cargo_failure_then_debug_and_release() {
        let temp = tempfile::tempdir_in(fixture_base()).unwrap();
        let root = crate_fixture(&temp);
        let src = root.join("src");
        fs::write(
            src.join("main.rs"),
            "fn main(){ synthetic_missing_function(); }",
        )
        .unwrap();
        assert!(!cargo(&root, &["build"]));
        let check = || inspect(&root, "target");
        let failed = check().unwrap();
        assert!(failed
            .entries
            .keys()
            .any(|p| p.ends_with("/output-bin-sample-app")));
        fs::write(src.join("main.rs"), "fn main(){ let unused = 1; }").unwrap();
        fs::write(src.join("lib.rs"), "pub fn example() -> i32 { 7 }").unwrap();
        assert!(cargo(&root, &["build"]));
        check().unwrap();
        assert!(cargo(&root, &["build", "--release"]));
        let complete = check().unwrap();
        for profile in ["debug", "release"] {
            assert!(complete
                .entries
                .contains_key(&format!("{profile}/sample-app.exe")));
            assert!(complete
                .entries
                .contains_key(&format!("{profile}/libsample_app.rlib")));
        }
        let dll = root.join("target/debug/deps/sample_app.dll");
        fs::copy(root.join("target/debug/sample-app.exe"), &dll).unwrap();
        assert!(
            check().is_err(),
            "A valid PE with no emission record is protected"
        );
        fs::remove_file(dll).unwrap();
        fs::write(root.join("target/debug/deps/notes.txt"), "personal work").unwrap();
        assert!(check().is_err());
        let mut removed = Removed::default();
        assert!(delete_output(&root, "target", &complete, &|| Ok(()), &mut removed).is_err());
        assert_eq!(removed.members, 0);
        fs::remove_file(root.join("target/debug/deps/notes.txt")).unwrap();
        let reviewed = check().unwrap();
        delete_output(&root, "target", &reviewed, &|| Ok(()), &mut removed).unwrap();
        assert_eq!(removed.logical, reviewed.bytes);
        assert!(removed.allocated > 0);
        assert!(!root.join("target").exists());
        assert!(src.join("main.rs").exists());
    }
}
