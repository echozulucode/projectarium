//! High-confidence compiler layouts for folders with otherwise ambiguous names.
//! Inspect names and metadata only. Check each directory before descending.
use super::has;
use model::linked;
use std::{cell::Cell, fs, path::Path};

pub(super) fn output(dir: &Path) -> Option<(&'static str, u64)> {
    let project = dir.parent()?;
    let layout = Layout::default();
    let reason = match dir.file_name()?.to_str()? {
        "bin" | "obj" if layout.dotnet(dir, project) => {
            Some(".NET compiler output. Restore and build to regenerate it.")
        }
        "build"
            if (has(project, "build.gradle.kts", false) || has(project, "build.gradle", false))
                && layout.gradle(dir) =>
        {
            Some("Gradle classes and archives. Build the project to regenerate them.")
        }
        ".dart_tool" if has(project, "pubspec.yaml", false) && layout.flutter(dir) => {
            Some("Flutter compiler cache. Restore packages and rebuild to regenerate it.")
        }
        _ => None,
    }?;
    Some((reason, layout.bytes.get()))
}

// Count bytes during validation so indexing can detect nested changes without
// listing these files a second time. Each candidate has its own accumulator.
#[derive(Default)]
struct Layout {
    bytes: Cell<u64>,
}

impl Layout {
    // Require a nonempty, entirely recognized layout. Do not follow a junction
    // or use a placeholder as evidence, even in a marker's parent directory.
    fn check(&self, dir: &Path, mut accepts: impl FnMut(&str, bool) -> bool) -> bool {
        let Ok(entries) = fs::read_dir(dir) else {
            return false;
        };
        let mut seen = false;
        for entry in entries {
            let Ok(entry) = entry else { return false };
            let Ok(name) = entry.file_name().into_string() else {
                return false;
            };
            let Ok(m) = fs::symlink_metadata(entry.path()) else {
                return false;
            };
            if linked(&m) || !(m.is_file() || m.is_dir()) || !accepts(&name, m.is_dir()) {
                return false;
            }
            if m.is_file() {
                self.bytes.set(self.bytes.get().saturating_add(m.len()));
            }
            seen = true;
        }
        seen
    }

    fn dotnet(&self, dir: &Path, project: &Path) -> bool {
        let obj = dir.ends_with("obj");
        if obj && !has(dir, "project.assets.json", false) {
            return false;
        }
        if !has(dir, "Debug", true) && !has(dir, "Release", true) {
            return false;
        }
        let Ok(entries) = fs::read_dir(project) else {
            return false;
        };
        // The project name must match the assembly in every configuration.
        entries.take(4096).flatten().any(|entry| {
            let Ok(name) = entry.file_name().into_string() else {
                return false;
            };
            let Some((assembly, extension)) = name.rsplit_once('.') else {
                return false;
            };
            if assembly.is_empty()
                || !matches!(extension, "csproj" | "fsproj" | "vbproj")
                || !has(project, &name, false)
            {
                return false;
            }
            // A different project in this directory may have partially matched.
            self.bytes.set(0);
            self.check(dir, |config, folder| {
                if !folder {
                    return obj
                        && (matches!(config, "project.assets.json" | "project.nuget.cache")
                            || config.strip_prefix(&name).is_some_and(|ext| {
                                matches!(
                                    ext,
                                    ".nuget.g.props" | ".nuget.g.targets" | ".nuget.dgspec.json"
                                )
                            }));
                }
                let config_dir = dir.join(config);
                matches!(config, "Debug" | "Release")
                    && self.check(&config_dir, |framework, folder| {
                        folder
                            && framework.starts_with("net")
                            && self.assembly_output(&config_dir.join(framework), assembly, obj)
                    })
            })
        })
    }

    fn assembly_output(&self, dir: &Path, assembly: &str, obj: bool) -> bool {
        let dll = format!("{assembly}.dll");
        if !has(dir, &dll, false) || (!obj && !has(dir, &format!("{assembly}.deps.json"), false)) {
            return false;
        }
        self.check(dir, |file, folder| {
            if folder {
                return obj
                    && matches!(file, "ref" | "refint")
                    && self.check(&dir.join(file), |f, d| !d && f == dll);
            }
            if file.ends_with(".dll") || file.ends_with(".pdb") {
                return true;
            }
            let suffix = file.strip_prefix(assembly).unwrap_or_default();
            if !obj {
                return matches!(suffix, ".deps.json" | ".runtimeconfig.json" | ".exe");
            }
            matches!(
                suffix,
                ".AssemblyInfo.cs"
                    | ".GlobalUsings.g.cs"
                    | ".GeneratedMSBuildEditorConfig.editorconfig"
            ) || file.ends_with(".cache")
                || file.ends_with(".FileListAbsolute.txt")
                || file == "apphost.exe"
                || (file.starts_with(".NET") && file.ends_with(".AssemblyAttributes.cs"))
        })
    }

    fn classes(&self, dir: &Path, depth: usize) -> bool {
        depth < 32
            && self.check(dir, |name, folder| {
                if folder {
                    self.classes(&dir.join(name), depth + 1)
                } else {
                    name.ends_with(".class")
                }
            })
    }
    fn gradle(&self, dir: &Path) -> bool {
        has(dir, "classes", true)
            && has(dir, "libs", true)
            && self.check(dir, |name, folder| {
                folder
                    && match name {
                        "classes" => self.classes(&dir.join(name), 0),
                        "libs" => self.check(&dir.join(name), |file, folder| {
                            !folder && file.ends_with(".jar")
                        }),
                        _ => false,
                    }
            })
    }

    fn flutter(&self, dir: &Path) -> bool {
        has(dir, "package_config.json", false)
            && has(dir, "flutter_build", true)
            && self.check(dir, |name, folder| {
                if !folder {
                    return matches!(
                        name,
                        "package_config.json" | "package_graph.json" | "version"
                    );
                }
                let build = dir.join(name);
                name == "flutter_build"
                    && self.check(&build, |hash, folder| {
                        let target = build.join(hash);
                        folder
                            && has(&target, "app.dill", false)
                            && self.check(&target, |file, folder| {
                                !folder
                                    && (matches!(
                                        file,
                                        "app.dill"
                                            | ".filecache"
                                            | "outputs.json"
                                            | "kernel_blob.bin"
                                    ) || file.ends_with(".stamp")
                                        || file.ends_with(".d"))
                            })
                    })
            })
    }
}
