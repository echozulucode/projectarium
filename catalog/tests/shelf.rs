//! The Archive section: ZIPs dropped into or moved out of the archive folder.
use catalog::Catalog;
use std::{fs, io::Write, path::Path};

fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in files {
        if name.ends_with('/') {
            zip.add_directory(*name, options).unwrap();
        } else {
            zip.start_file(*name, options).unwrap();
            zip.write_all(data).unwrap();
        }
    }
    zip.finish().unwrap();
}

fn cache_files(home: &Path) -> usize {
    fs::read_dir(home.join("ArchiveIndex"))
        .map(|d| d.count())
        .unwrap_or(0)
}

#[test]
fn lists_searches_previews_and_extracts_dropped_zips() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("state");
    let cat = Catalog::at(home.clone()).unwrap();

    // No archive folder yet: an empty shelf, and nothing created.
    let empty = cat.shelf().unwrap();
    assert!(empty.archives.is_empty());
    assert!(!home.join("Archives").exists());

    let archives = home.join("Archives");
    make_zip(
        &archives.join("old-tool.zip"),
        &[
            ("old-tool/", b""),
            ("old-tool/README.md", b"# Old tool\nNotes kept here.\n"),
            ("old-tool/logs/run-2024.log", b"started\nfinished\n"),
            ("old-tool/data.bin", &[0, 1, 2, 3, 0, 9]),
        ],
    );
    make_zip(
        &archives.join("cold/web-app.zip"),
        &[("web-app/src/main.ts", b"console.log('hi')\n")],
    );
    // Half-made bundles and non-ZIP files are not archives.
    make_zip(&archives.join("packing-1234/project.zip"), &[("x", b"x")]);
    fs::write(archives.join("notes.txt"), "not a zip").unwrap();
    fs::write(archives.join("broken.zip"), "not really a zip").unwrap();
    // A bundle Projectarium made is named after its project.
    let bundle = archives.join("archive-0b7e8f2c-4d1a-4c9e-9a51-3f2b6c7d8e90");
    // Since PA-I72 its ZIP is named YYYYMMDD-<project>.zip.
    make_zip(
        &bundle.join("20261222-fixture-crate.zip"),
        &[("lib.rs", b"fn main() {}\n")],
    );
    fs::write(
        bundle.join("receipt.json"),
        r#"{"source":"C:\\code\\fixture-crate","other":1}"#,
    )
    .unwrap();

    // Private files kept beside a bundle's ZIP are counted, never listed.
    let private = bundle.join("private").join("config");
    fs::create_dir_all(&private).unwrap();
    fs::write(bundle.join("private").join(".env"), "SECRET=x").unwrap();
    make_zip(&private.join("keys.zip"), &[("id_rsa", b"x")]);

    let shelf = cat.shelf().unwrap();
    let mut names: Vec<_> = shelf.archives.iter().map(|a| a.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["broken", "fixture-crate", "old-tool", "web-app"]);
    let old = shelf
        .archives
        .iter()
        .find(|a| a.name == "old-tool")
        .unwrap();
    assert_eq!(old.files, Some(4));
    assert_eq!(old.relative, "old-tool.zip");
    assert!(!old.bundle);
    let made = shelf.archives.iter().find(|a| a.bundle).unwrap();
    assert_eq!(made.name, "fixture-crate");
    assert_eq!(made.private, 2);
    assert!(cat.shelf_search("id_rsa").unwrap().is_empty());
    let broken = shelf.archives.iter().find(|a| a.name == "broken").unwrap();
    assert!(broken.problem.is_some() && broken.files.is_none());
    assert_eq!(cache_files(&home), 3);

    // Browse one archive.
    let contents = cat.shelf_files("Archives/old-tool.zip").unwrap();
    assert!(contents
        .files
        .iter()
        .any(|f| f.path == "old-tool/logs/run-2024.log" && f.bytes == 17 && !f.directory));
    assert!(contents.files.iter().any(|f| f.directory));

    // Search filenames across archives, every word must match.
    let hits = cat.shelf_search("LOG 2024").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].files[0].path, "old-tool/logs/run-2024.log");
    let hits = cat.shelf_search("web").unwrap();
    assert!(hits.iter().any(|m| m.named && m.archive.name == "web-app"));
    assert!(cat.shelf_search("   ").unwrap().is_empty());

    // Preview text, refuse to render binary.
    let p = cat
        .shelf_preview("Archives/old-tool.zip", "old-tool/README.md")
        .unwrap();
    assert_eq!(p.text.as_deref(), Some("# Old tool\nNotes kept here.\n"));
    assert!(!p.truncated);
    let p = cat
        .shelf_preview("Archives/old-tool.zip", "old-tool/data.bin")
        .unwrap();
    assert!(p.text.is_none());
    assert!(cat
        .shelf_preview("Archives/old-tool.zip", "old-tool/missing")
        .is_err());
    // Only ZIPs found in the folder can be opened.
    assert!(cat.shelf_files("Archives/../catalog.sqlite").is_err());
    assert!(cat
        .shelf_files("Archives/packing-1234/project.zip")
        .is_err());

    // Extract a single file.
    let out = tmp.path().join("out");
    fs::create_dir(&out).unwrap();
    let dest = out.join("run.log");
    let n = cat
        .shelf_extract("Archives/old-tool.zip", "old-tool/logs/run-2024.log", &dest)
        .unwrap();
    assert_eq!(n, 17);
    assert_eq!(fs::read_to_string(&dest).unwrap(), "started\nfinished\n");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    assert!(cat
        .shelf_extract("Archives/old-tool.zip", "old-tool/", &out.join("x"))
        .is_err());

    // Moved out by hand: gone from the list, and its saved file list dropped.
    fs::rename(
        archives.join("cold/web-app.zip"),
        tmp.path().join("web-app.zip"),
    )
    .unwrap();
    let shelf = cat.shelf().unwrap();
    assert_eq!(shelf.dropped, 1);
    assert_eq!(shelf.archives.len(), 3);
    assert_eq!(cache_files(&home), 2);
    assert!(cat.shelf_files("Archives/cold/web-app.zip").is_err());

    // Replaced with different contents: the list is read again.
    make_zip(
        &archives.join("old-tool.zip"),
        &[("old-tool/only.txt", b"one file now, a little longer")],
    );
    let again = cat.shelf_files("Archives/old-tool.zip").unwrap();
    assert_eq!(again.files.len(), 1);

    // A new catalog on the same home reuses saved lists.
    let reopened = Catalog::at(home.clone()).unwrap();
    assert_eq!(reopened.shelf().unwrap().archives.len(), 3);
    assert_eq!(cache_files(&home), 2);
}

#[cfg(windows)]
#[test]
fn does_not_follow_linked_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("state");
    let cat = Catalog::at(home.clone()).unwrap();
    let outside = tmp.path().join("outside");
    make_zip(&outside.join("elsewhere.zip"), &[("a.txt", b"a")]);
    fs::create_dir_all(home.join("Archives")).unwrap();
    let link = home.join("Archives").join("linked");
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&outside)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(cat.shelf().unwrap().archives.is_empty());
}

/// `cargo test --test shelf listing_speed -- --ignored --nocapture`
#[test]
#[ignore]
fn listing_speed() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("state");
    let cat = Catalog::at(home.clone()).unwrap();
    let names: Vec<String> = (0..40_000)
        .map(|i| format!("app/node_modules/pkg{}/lib/file{i}.js", i % 900))
        .collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    make_zip(&home.join("Archives/big.zip"), &files);
    let t = std::time::Instant::now();
    assert_eq!(cat.shelf().unwrap().archives[0].files, Some(40_000));
    let cold = t.elapsed();
    let t = std::time::Instant::now();
    cat.shelf().unwrap();
    let warm = t.elapsed();
    let reopened = Catalog::at(home.clone()).unwrap();
    let t = std::time::Instant::now();
    reopened.shelf().unwrap();
    let saved = t.elapsed();
    let t = std::time::Instant::now();
    let hits = cat.shelf_search("pkg12 file").unwrap();
    let search = t.elapsed();
    let json = fs::read_dir(home.join("ArchiveIndex"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    println!(
        "40,000 entries: cold {cold:?}, memory {warm:?}, saved list {saved:?}, search {search:?} ({} hits), list file {} KB",
        hits[0].files.len() + hits[0].more,
        json.metadata().unwrap().len() / 1024
    );
}
