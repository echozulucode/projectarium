use index::*;
use model::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
struct Library {
    _temp: tempfile::TempDir,
    root: Root,
    db: PathBuf,
}
impl Library {
    fn new() -> Self {
        let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
        let db = temp.path().join("cache.sqlite");
        let path = temp.path().join("library");
        fs::create_dir(&path).unwrap();
        init(&db).unwrap();
        Self {
            _temp: temp,
            root: Root {
                id: "alpha".into(),
                path,
                ..Default::default()
            },
            db,
        }
    }
    fn project(&self, name: &str, body: &str) -> Candidate {
        let path = self.root.path.join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("README.md"), body).unwrap();
        Candidate {
            id: identity(&path).unwrap(),
            path,
            ..Default::default()
        }
    }
    fn refresh(&self, items: &[Candidate], force: bool) -> Counters {
        let event = publish(
            &self.db,
            &self.root,
            batch(items),
            force,
            &AtomicBool::new(false),
            &|_| {},
        )
        .unwrap();
        assert_eq!(event.outcome, ScanOutcome::Complete);
        event.counters
    }
    fn find(&self, text: &str) -> Vec<ProjectSummary> {
        search(
            &self.db,
            &Query {
                text: text.into(),
                ..Default::default()
            },
        )
        .unwrap()
    }
}
fn batch(items: &[Candidate]) -> Batch {
    Batch {
        projects: items.to_vec(),
        event: ScanEvent {
            outcome: ScanOutcome::Complete,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn ranked_search_dates_and_scope() {
    let lib = Library::new();
    let mut a = lib.project("Ålunar atlas", "nothing");
    a.commit = Some(123);
    let b = lib.project("other", "# Blue\nlunar phases");
    fs::write(b.path.join("main.rs"), "secretsentinel").unwrap();
    let c = lib.project("third", "# Lunar history");
    let counters = lib.refresh(&[a.clone(), b.clone(), c], false);
    assert_eq!(
        counters.bytes,
        ("nothing# Blue\nlunar phases# Lunar history").len() as u64
    );
    assert!(lib.find("secretsentinel").is_empty());
    assert_eq!(lib.find("lun").last().unwrap().candidate.id, b.id);
    assert_eq!(lib.find("ÅLU")[0].candidate.id, a.id);
    assert!(lib.find("pha")[0].snippet.contains("phases"));
    assert!(lib.find("missing \" OR *").is_empty());
    let matches = search(
        &lib.db,
        &Query {
            since: Some(123),
            until: Some(123),
            license: Some("absent".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].candidate.id, a.id);
}

#[test]
fn warm_rename_incremental_delete_and_forced_rewrite() {
    let lib = Library::new();
    let mut a = lib.project("orchard", "plum");
    let b = lib.project("stable", "untouched");
    let mut items = vec![a.clone(), b];
    assert_eq!(lib.refresh(&items, false).readmes, 2);
    assert_eq!(lib.refresh(&items, false).bytes, 0);
    let new_path = lib.root.path.join("meadow");
    fs::rename(&a.path, &new_path).unwrap();
    a.path = new_path;
    items[0] = a.clone();
    items.push(lib.project("new", "rose"));
    assert_eq!(lib.refresh(&items, false).readmes, 1);
    assert!(lib.find("orchard").is_empty());
    assert_eq!(lib.find("meadow")[0].candidate.id, a.id);
    let path = a.path.join("README.md");
    fs::write(&path, "cherry").unwrap();
    assert_eq!(lib.refresh(&items, false).readmes, 1);
    assert!(lib.find("plum").is_empty());
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, "banana").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert_eq!(lib.refresh(&items, false).readmes, 0);
    assert!(lib.find("banana").is_empty());
    assert_eq!(lib.refresh(&items, true).readmes, 3);
    assert!(lib.find("cherry").is_empty());
    assert_eq!(lib.find("banana").len(), 1);
    items.pop();
    lib.refresh(&items, false);
    assert!(lib.find("rose").is_empty());
}

#[test]
fn readers_cancel_and_failed_scans_keep_previous_generation() {
    let lib = Library::new();
    let a = lib.project("cached", "oldcontent");
    lib.refresh(&[a], false);
    // Freshness is recorded in whole seconds.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let cancel = AtomicBool::new(false);
    let result = publish(
        &lib.db,
        &lib.root,
        batch(&[lib.project("brandnew", "fresh")]),
        false,
        &cancel,
        &|_| {
            assert_eq!(lib.find("oldcontent").len(), 1);
            cancel.store(true, Ordering::Relaxed);
        },
    )
    .unwrap();
    assert_eq!(result.outcome, ScanOutcome::Canceled);
    assert!(lib.find("brandnew").is_empty());
    assert!(lib.find("oldcontent")[0].stale);
    // Anything that ends without confirming the project leaves it stale; a
    // pass in progress keeps whatever state came before it.
    for (outcome, stale) in [
        (ScanOutcome::Unavailable, true),
        (ScanOutcome::Partial, true),
        (ScanOutcome::Scanning, true),
    ] {
        mark(
            &lib.db,
            &ScanEvent {
                root: lib.root.id.clone(),
                outcome,
                ..Default::default()
            },
        )
        .unwrap();
        let state = states(&lib.db, std::slice::from_ref(&lib.root))
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(state.generation, 1);
        assert_ne!(state.last.outcome, ScanOutcome::Scanning);
        assert_eq!(lib.find("oldcontent")[0].stale, stale, "{outcome:?}");
    }
    let a = lib.find("oldcontent")[0].candidate.clone();
    lib.refresh(&[a], false);
    mark(
        &lib.db,
        &ScanEvent {
            root: lib.root.id.clone(),
            outcome: ScanOutcome::Scanning,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!lib.find("oldcontent")[0].stale);
}

#[test]
fn bounded_content_and_shared_membership() {
    let mut lib = Library::new();
    let a = lib.project("large", &format!("{}beyondlimit", "word ".repeat(55000)));
    let items = vec![a.clone()];
    assert_eq!(lib.refresh(&items, false).bytes, 262144);
    let preview = detail(&lib.db, &a.id).unwrap();
    assert!(preview.project.truncated);
    assert_eq!(preview.readme.len(), 262144);
    assert!(lib.find("beyondlimit").is_empty());
    lib.root.id = "beta".into();
    lib.refresh(&items, false);
    assert_eq!(lib.find("")[0].roots.len(), 2);
    forget(&lib.db, "alpha").unwrap();
    assert_eq!(lib.find("")[0].roots, ["beta"]);
    forget(&lib.db, "beta").unwrap();
    assert!(lib.find("").is_empty());
    assert!(detail(&lib.db, &a.id).is_err());
}

#[test]
fn conservative_license_evidence() {
    let lib = Library::new();
    let a = lib.project("notebook", "note");
    let items = vec![a.clone()];
    let status = || {
        lib.refresh(&items, false);
        lib.find("")[0].license.clone()
    };
    assert_eq!(status(), "absent");
    let path = a.path.join("LICENCE.txt");
    fs::write(&path, "no declaration").unwrap();
    assert_eq!(status(), "unrecognized");
    fs::write(&path, "SPDX-License-Identifier: LicenseRef-Local").unwrap();
    assert_eq!(status(), "custom");
    fs::write(&path, "SPDX-License-Identifier: MIT").unwrap();
    assert_eq!(status(), "MIT");
    fs::write(a.path.join("COPYING"), "SPDX-License-Identifier: ISC").unwrap();
    assert_eq!(status(), "conflicting");
    fs::create_dir(a.path.join("LICENSE")).unwrap();
    assert_eq!(status(), "unknown");
}

#[test]
fn unrelated_assets_are_not_license_documents() {
    let lib = Library::new();
    let a = lib.project("code", "hello");
    fs::write(a.path.join("LICENSE.rs"), "SPDX-License-Identifier: MIT").unwrap();
    fs::write(a.path.join("COPYING.pdf"), "SPDX-License-Identifier: ISC").unwrap();
    let counters = lib.refresh(&[a], false);
    assert_eq!(counters.bytes, 5);
    assert_eq!(lib.find("")[0].license, "absent");
}

#[test]
fn partial_pass_adds_valid_siblings_without_pruning_or_advancing() {
    let lib = Library::new();
    let a = lib.project("visible", "first");
    let b = lib.project("next", "second");
    let mut changed = lib.project("replaced", "mismatch");
    changed.id = "unexpected".into();
    let scan = |items: &[Candidate], outcome| {
        let mut input = batch(items);
        input.event.outcome = outcome;
        let done = publish(
            &lib.db,
            &lib.root,
            input,
            false,
            &AtomicBool::new(false),
            &|_| {},
        )
        .unwrap();
        assert_eq!(done.outcome, ScanOutcome::Partial);
        states(&lib.db, std::slice::from_ref(&lib.root)).unwrap()[0].generation
    };
    // A partial pass confirms what it checked, without advancing.
    assert_eq!(scan(std::slice::from_ref(&a), ScanOutcome::Partial), 0);
    assert!(!lib.find("first")[0].stale);
    lib.refresh(&[a], false);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(scan(&[changed, b.clone()], ScanOutcome::Complete), 1);
    assert_eq!(lib.find("").len(), 2);
    // Not seen by the latest pass, so not pruned but stale.
    assert!(lib.find("first")[0].stale);
    assert!(!lib.find("second")[0].stale);
    assert!(lib.find("mismatch").is_empty());
    lib.refresh(&[b], false);
    assert!(lib.find("first").is_empty());
    assert!(!lib.find("second")[0].stale);
}

#[test]
fn common_license_texts_are_recognized_without_spdx_lines() {
    let lib = Library::new();
    let a = lib.project("tool", "tool");
    let items = vec![a.clone()];
    let status = || {
        lib.refresh(&items, false);
        lib.find("")[0].license.clone()
    };
    let mit = "MIT License\r\n\r\nCopyright (c) 2020 Fixture\r\n\r\nPermission is hereby granted, free of charge, to any person obtaining a copy\r\nof this software and associated documentation files (the \"Software\"), to deal\r\nin the Software without restriction.\r\n\r\nThe above copyright notice and this permission notice shall be included in all\r\ncopies or substantial portions of the Software.\r\n";
    let apache = "\n                                 Apache License\n                           Version 2.0, January 2004\n                        http://www.apache.org/licenses/\n\n   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION\n";
    fs::write(a.path.join("LICENSE"), mit).unwrap();
    assert_eq!(status(), "MIT");
    fs::write(a.path.join("LICENSE"), apache).unwrap();
    assert_eq!(status(), "Apache-2.0");
    fs::remove_file(a.path.join("LICENSE")).unwrap();
    fs::write(a.path.join("LICENSE-MIT"), mit).unwrap();
    fs::write(a.path.join("LICENSE-APACHE"), apache).unwrap();
    assert_eq!(status(), "Apache-2.0 OR MIT");
    fs::write(a.path.join("LICENSE-APACHE"), "our own terms").unwrap();
    assert_eq!(status(), "conflicting");
}
