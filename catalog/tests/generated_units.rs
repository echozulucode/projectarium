#![cfg(windows)]
use catalog::Catalog;
use model::*;
use std::{fs, path::Path, process::Command};

fn git(path: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_uppercase().starts_with("GIT_") {
            command.env_remove(k);
        }
    }
    let out = command
        .current_dir(path)
        .env("GIT_CONFIG_GLOBAL", path.join(".fixture-empty"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
}
#[test]
fn marked_builds_are_whole_units_but_lookalikes_survive() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let root = temp.path().join("work");
    let app = root.join("demo");
    fs::create_dir_all(&app).unwrap();
    git(&app, &["init", "-q", "-b", "main"]);
    for marker in [
        "project.godot",
        "CMakeLists.txt",
        "next.config.js",
        "package.json",
    ] {
        fs::write(app.join(marker), "{}").unwrap();
    }
    git(&app, &["add", "."]);
    git(&app, &["commit", "-qm", "baseline"]);
    for file in [
        ".godot/.gdignore",
        ".godot/imported/texture.ctex",
        ".godot/uid_cache.bin",
        "build/CMakeCache.txt",
        "build/CMakeFiles/demo.dir/main.obj",
        "custom-build/BUILD_ID",
        "custom-build/build-manifest.json",
        "custom-build/server/index.js",
        "src/BUILD_ID",
        "src/build-manifest.json",
        "src/server/index.js",
        "other-build/BUILD_ID",
        "other-build/server/index.js",
        "mixed-build/BUILD_ID",
        "mixed-build/build-manifest.json",
        "mixed-build/server/index.js",
        "mixed-build/main.rs",
        "other/project.godot",
        "other/.godot/.gdignore",
        "other/.godot/imported/foo.ctex",
        "other/.godot/main.gd",
        "native/CMakeLists.txt",
        "native/build/CMakeCache.txt",
        "native/build/CMakeFiles/demo.dir/main.obj",
        "native/build/CMakeLists.txt",
        "native/build/main.cpp",
        "out/vs/CMakeCache.txt",
        "out/vs/CMakeFiles/demo.dir/main.obj",
        "out/vs/demo.sln",
        "out/vs/_deps/lib-src/CMakeLists.txt",
        "mine/CMakeCache.txt",
        "mine/CMakeFiles/demo.dir/main.obj",
        "mine/_deps/own-src/notes.txt",
    ] {
        let p = app.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }
    // PA-I72: CMake FetchContent clones (they name a remote) go with the
    // build tree; a repository without a remote may be someone's only copy.
    let fetched = app.join("out/vs/_deps/lib-src");
    git(&fetched, &["init", "-q"]);
    git(
        &fetched,
        &["remote", "add", "origin", "https://example.invalid/lib.git"],
    );
    let own = app.join("mine/_deps/own-src");
    git(&own, &["init", "-q", "-b", "main"]);
    git(&own, &["add", "."]);
    git(&own, &["commit", "-qm", "only copy"]);
    // A tool's scratch project with no commits (corrosion's `cargo new`).
    let scratch = app.join("out/vs/corrosion/required_libs");
    fs::create_dir_all(&scratch).unwrap();
    fs::write(scratch.join("Cargo.toml"), "x").unwrap();
    git(&scratch, &["init", "-q"]);
    let cat = Catalog::at(temp.path().join("state")).unwrap();
    cat.add(root, false, true).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    let id = identity(&app).unwrap();
    for mode in [PreviewMode::Squeaky, PreviewMode::Artifacts] {
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        // PA-I72: Godot owns `.godot` beside project.godot whatever is in
        // it. The in-source CMake tree (native/build) still survives.
        assert_eq!(plan.entries.len(), 5, "{plan:?}");
        assert!(
            plan.entries
                .iter()
                .any(|e| e.source == app.join("out/vs") && e.directory),
            "{plan:?}"
        );
        for (folder, bytes) in [
            (".godot", 3),
            ("build", 2),
            ("custom-build", 3),
            ("other/.godot", 3),
        ] {
            assert!(
                plan.entries.iter().any(|e| e.source == app.join(folder)
                    && e.recommended
                    && e.directory
                    && e.bytes == bytes),
                "{plan:?}"
            );
        }
        if mode == PreviewMode::Artifacts {
            let chosen = plan.entries.iter().map(|e| e.id.clone()).collect();
            let receipt = cat
                .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
                .unwrap();
            assert!(
                receipt.items.iter().all(|i| i.status == "deleted"),
                "{receipt:?}"
            );
        }
    }
    for dir in [".godot", "build", "custom-build", "other/.godot", "out/vs"] {
        assert!(!app.join(dir).exists());
    }
    for file in [
        "src/server/index.js",
        "other-build/BUILD_ID",
        "mixed-build/main.rs",
        "mine/_deps/own-src/notes.txt",
        "native/build/CMakeFiles/demo.dir/main.obj",
        "native/build/CMakeLists.txt",
        "native/build/main.cpp",
    ] {
        assert!(app.join(file).is_file());
    }
}

fn write_files(root: &Path, files: &[&str]) {
    for file in files {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
}

fn checkout(temp: &Path, markers: &[&str]) -> (Catalog, std::path::PathBuf, String) {
    let root = temp.join("work");
    let app = root.join("workspace");
    write_files(&app, markers);
    git(&app, &["init", "-q", "-b", "main"]);
    git(&app, &["add", "."]);
    git(&app, &["commit", "-qm", "fixture"]);
    let cat = Catalog::at(temp.join("state")).unwrap();
    cat.add(root, false, true).unwrap();
    cat.scan(None, false, &|_| {}).unwrap();
    let id = identity(&app).unwrap();
    (cat, app, id)
}

#[test]
fn bare_repository_blocks_the_whole_dependency_tree() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = checkout(temp.path(), &["package.json"]);
    let repo = app.join("node_modules/demo/backup.git");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--bare", "-q"]);
    for mode in [PreviewMode::Artifacts, PreviewMode::Squeaky] {
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        assert!(plan.entries.is_empty(), "{mode:?} offered the repository");
        assert!(
            plan.exclusions.iter().any(|s| s.contains("repository")),
            "{plan:?}"
        );
    }
    assert!(repo.join("HEAD").exists());
}

#[test]
fn compiler_units_require_matching_projects_and_outputs() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = checkout(
        temp.path(),
        &[
            "service/App.csproj",
            "java/build.gradle.kts",
            "mobile/pubspec.yaml",
            "mixed/App.csproj",
            "mixed/build.gradle",
            "mixed/pubspec.yaml",
        ],
    );
    let outputs = [
        "service/bin/Debug/net8.0/App.deps.json",
        "service/bin/Debug/net8.0/App.dll",
        "service/obj/project.assets.json",
        "service/obj/Debug/net8.0/App.dll",
        "java/build/classes/java/main/App.class",
        "java/build/libs/demo.jar",
        "mobile/.dart_tool/package_config.json",
        "mobile/.dart_tool/flutter_build/hash/app.dill",
    ];
    let kept = [
        "mixed/bin/Debug/net8.0/App.deps.json",
        "mixed/bin/Debug/net8.0/App.dll",
        "mixed/bin/Debug/net8.0/Program.cs",
        "mixed/obj/project.assets.json",
        "mixed/obj/Debug/net8.0/Other.dll",
        "mixed/build/classes/java/main/App.class",
        "mixed/build/libs/demo.jar",
        "mixed/build/src/Notes.java",
        "mixed/.dart_tool/package_config.json",
        "mixed/.dart_tool/flutter_build/hash/main.dart",
        "unknown/bin/Debug/net8.0/App.dll",
        "unknown/bin/Debug/net8.0/App.deps.json",
    ];
    write_files(&app, &outputs);
    write_files(&app, &kept);
    let units = [
        "service/bin",
        "service/obj",
        "java/build",
        "mobile/.dart_tool",
    ];
    for mode in [PreviewMode::Squeaky, PreviewMode::Artifacts] {
        let now = std::time::Instant::now();
        let plan = cat.cleanup_options(vec![id.clone()], mode).unwrap();
        eprintln!("{mode:?} {:?} {} units", now.elapsed(), plan.entries.len());
        assert_eq!(plan.entries.len(), units.len(), "{plan:?}");
        for unit in units {
            assert!(
                plan.entries.iter().any(|e| e.source == app.join(unit)
                    && e.recommended
                    && e.directory
                    && !e.recycle
                    && e.bytes == 2),
                "{unit}"
            );
        }
        if mode == PreviewMode::Artifacts {
            let chosen = plan.entries.iter().map(|e| e.id.clone()).collect();
            let receipt = cat
                .confirm_cleanup(plan.operation_id, chosen, vec![], |_, _, _| {})
                .unwrap();
            assert_eq!(receipt.items.len(), units.len());
            assert!(
                receipt.items.iter().all(|item| item.status == "deleted"),
                "{receipt:?}"
            );
        }
    }
    for unit in units {
        assert!(!app.join(unit).exists());
    }
    for file in kept {
        assert!(app.join(file).is_file());
    }
}

#[test]
fn compiler_marker_drift_and_linked_configuration_prevent_deletion() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = checkout(temp.path(), &["App.csproj", "build.gradle"]);
    let outside = temp.path().join("outside");
    write_files(&outside, &["net8.0/App.deps.json", "net8.0/App.dll"]);
    fs::create_dir(app.join("bin")).unwrap();
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(app.join("bin").join("Debug"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(status.status.success());
    write_files(
        &app,
        &["build/classes/java/main/App.class", "build/libs/demo.jar"],
    );
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    assert_eq!(plan.entries.len(), 1);
    assert!(plan.entries[0].source.ends_with("build"));
    fs::rename(app.join("build.gradle"), app.join("previous.gradle")).unwrap();
    let result = cat.confirm_cleanup(
        plan.operation_id,
        vec![plan.entries[0].id.clone()],
        vec![],
        |_, _, _| {},
    );
    // PA-I72: the folder whose project marker disappeared is reported on
    // its own and kept.
    assert_eq!(result.unwrap().items[0].status, "blocked");
    assert!(app.join("build/libs/demo.jar").is_file());
    assert!(outside.join("net8.0/App.dll").is_file());
}

#[test]
fn restart_updates_nested_compiler_bytes_without_reindexing_the_root() {
    let temp = tempfile::tempdir_in(fixture_base()).unwrap();
    let (cat, app, id) = checkout(temp.path(), &["App.csproj"]);
    let dll = "bin/Debug/net8.0/App.dll";
    write_files(&app, &[dll, "bin/Debug/net8.0/App.deps.json"]);
    assert_eq!(cat.output_bytes(&id, || false).unwrap(), 2);
    drop(cat);
    let reopen = || Catalog::at(temp.path().join("state")).unwrap();
    let cat = reopen();
    assert_eq!(cat.catch_up(&|_| {}).unwrap().unchanged, 1);
    drop(cat);
    fs::write(app.join(dll), vec![42u8; 1 << 20]).unwrap();
    let cat = reopen();
    let report = cat.catch_up(&|_| {}).unwrap();
    assert!(report.rescanned.is_empty());
    assert_eq!(report.changed.len(), 1);
    let saved = cat.output_bytes(&id, || false).unwrap();
    assert_eq!(saved, 1_048_577);
    let plan = cat
        .cleanup_options(vec![id], PreviewMode::Artifacts)
        .unwrap();
    assert_eq!(saved, plan.entries[0].bytes);
}
