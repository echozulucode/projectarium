use activity::assess;
use model::*;
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, UNIX_EPOCH},
};
const OLD: u64 = 1_500_000_000;
const NOW: i64 = 1_800_000_000;
fn write(dir: &Path, name: &str, text: &str, secs: u64) {
    let file = dir.join(name);
    fs::write(&file, text).unwrap();
    fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}
fn fixture_git(dir: &Path) -> Command {
    let mut git = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            git.env_remove(key);
        }
    }
    git.current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".empty"))
        .args(["-c", "core.fsmonitor=false"]);
    git
}
fn git(dir: &Path, args: &[&str], time: u64) {
    let date = format!("{time} +0000");
    let o = fixture_git(dir)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{:?}",
        String::from_utf8_lossy(&o.stderr)
    );
}
fn fixture() -> (tempfile::TempDir, Candidate) {
    let t = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let dir = t.path().join("Test & café");
    fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"], OLD);
    write(&dir, ".gitignore", "private/\ntarget/\n", OLD);
    write(&dir, "a.rs", "original", OLD);
    git(&dir, &["add", "."], OLD);
    git(&dir, &["commit", "-qm", "first"], OLD);
    let c = Candidate {
        id: identity(&dir).unwrap(),
        path: dir,
        ..Default::default()
    };
    (t, c)
}
#[test]
fn dormant_and_old_dirty_badges() {
    let (_t, c) = fixture();
    let d = &c.path;
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.rating, "dormant", "{a:?}");
    assert_eq!(a.unstaged, Some(false));
    assert_eq!(a.staged, Some(false));
    write(d, "a.rs", "staged", OLD);
    git(d, &["add", "a.rs"], OLD);
    write(d, "a.rs", "drift", OLD);
    write(d, "untracked.py", "test", OLD);
    fs::create_dir(d.join("private")).unwrap();
    write(d, "private/new.py", "secret", NOW as u64);
    let index = fs::read(d.join(".git/index")).unwrap();
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.rating, "dormant", "{a:?}");
    assert_eq!(a.staged, Some(true));
    assert_eq!(a.unstaged, Some(true));
    assert_eq!(a.untracked, Some(true));
    assert_eq!(a.ignored, Some(true));
    assert_eq!(fs::read(d.join(".git/index")).unwrap(), index);
}
#[test]
fn recent_copy_sparse_and_active() {
    let (_t, c) = fixture();
    let d = &c.path;
    write(d, "a.rs", "original", NOW as u64);
    write(d, "more.py", "new", NOW as u64);
    fs::create_dir(d.join("target")).unwrap();
    write(d, "target/out.rs", "ignored", NOW as u64);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.rating, "low", "{a:?}");
    assert_eq!(a.last_commit, Some(OLD as i64));
    assert_eq!(a.recent_paths, Some(2));
    assert!(a.notes.iter().any(|s| s.contains("copies")));
    write(d, "other.rs", "x", NOW as u64);
    write(d, "extra.h", "y", NOW as u64);
    assert_eq!(assess(&c, 6, NOW).unwrap().rating, "active");
}

#[test]
fn detached_head_with_recent_local_branch() {
    let (_t, c) = fixture();
    let d = &c.path;
    git(d, &["commit", "-qm", "new", "--allow-empty"], NOW as u64);
    git(d, &["checkout", "-q", "--detach", "HEAD^"], OLD);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.detached, Some(true));
    assert_eq!(a.last_commit, Some(NOW));
    assert_eq!(a.rating, "review");
}

#[test]
fn shallow_has_limited_confidence() {
    let (_t, c) = fixture();
    let d = &c.path;
    let head = fixture_git(d).args(["rev-parse", "HEAD"]).output().unwrap();
    fs::write(d.join(".git/shallow"), head.stdout).unwrap();
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.shallow, Some(true));
    assert_eq!(a.confidence, "limited");
    assert_eq!(a.rating, "review");
}

#[test]
fn folder_has_no_git_claims_and_months_clamp() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let c = Candidate {
        id: identity(tmp.path()).unwrap(),
        path: tmp.path().into(),
        kind: DiscoveryKind::Folder,
        ..Default::default()
    };
    let a = assess(&c, 1, 1711843200).unwrap(); // March 31, 2024 UTC
    assert_eq!(a.since, 1709164800);
    assert_eq!(a.untracked, None);
    assert_eq!(a.last_commit, None);
    assert_eq!(a.staged, None);
    assert!(assess(&c, 0, NOW).is_err());
    assert!(assess(&c, 121, NOW).is_err());
}

#[test]
fn individual_folder_dates_include_artwork_and_documents() {
    let tmp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    let c = Candidate {
        id: identity(tmp.path()).unwrap(),
        path: tmp.path().into(),
        kind: DiscoveryKind::Folder,
        ..Default::default()
    };
    write(tmp.path(), "canvas.xcf", "artwork", OLD);
    assert_eq!(assess(&c, 6, NOW).unwrap().last_write, None);
    let art = activity::assess_individual(&c, 6, NOW).unwrap();
    assert_eq!(art.last_write, Some(OLD as i64));
    assert_eq!(art.confidence, "limited");
    assert_eq!(art.recent_paths, Some(0));
    write(tmp.path(), "budget.xlsx", "workbook", NOW as u64 - 10);
    let updated = activity::assess_individual(&c, 6, NOW).unwrap();
    assert_eq!(updated.last_write, Some(NOW - 10));
    assert_eq!(updated.recent_paths, Some(1));
}

#[test]
fn ignored_reference_and_generated_noise_are_not_source_dates() {
    let (_t, c) = fixture();
    let d = &c.path;
    fs::create_dir_all(d.join("private/reference")).unwrap();
    git(&d.join("private/reference"), &["init", "-q"], OLD);
    write(d, "private/reference/new.rs", "test", NOW as u64);
    fs::create_dir(d.join("node_modules")).unwrap();
    write(d, "node_modules/other.js", "test", NOW as u64);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.recent_paths, Some(0), "{a:?}");
    assert_eq!(a.rating, "dormant");
    assert_eq!(a.ignored, Some(true));
    assert_eq!(a.untracked, None);
    assert_eq!(a.confidence, "limited");
}

#[test]
fn combined_observation_reuses_local_history_and_respects_remote_coverage() {
    let (_t, c) = fixture();
    let d = &c.path;
    let observe = || activity::observe(&c, 6, NOW, &[7; 32]).unwrap();
    let (signals, a) = observe();
    assert_eq!(a.shallow, Some(false));
    assert_eq!(a.detached, Some(false));
    assert_eq!(a.rating, "dormant");
    assert_eq!(signals.local_commits, Some(1));
    git(d, &["update-ref", "refs/remotes/example/main", "HEAD"], OLD);
    let (signals, _) = observe();
    assert_eq!(signals.local_commits, Some(0));
    git(d, &["checkout", "-q", "--detach", "HEAD"], OLD);
    git(
        d,
        &["commit", "--allow-empty", "-qm", "detached"],
        NOW as u64,
    );
    let (signals, a) = observe();
    assert_eq!(signals.local_commits, Some(1));
    assert_eq!(a.detached, Some(true));
    assert_eq!(a.last_commit, Some(NOW));
    assert_eq!(a.rating, "review");
    fs::write(
        d.join(".git/shallow"),
        fs::read(d.join(".git/HEAD")).unwrap(),
    )
    .unwrap();
    let (signals, a) = observe();
    assert_eq!(signals.local_commits, None);
    assert_eq!(a.shallow, Some(true));
    assert_eq!(a.confidence, "limited");
}

#[test]
fn nested_checks_preserve_unknown_when_only_some_repositories_are_ignored() {
    let (_t, c) = fixture();
    for p in ["private/one", "private/two", "visible"] {
        let d = c.path.join(p);
        fs::create_dir_all(&d).unwrap();
        git(&d, &["init", "-q"], OLD);
    }
    let (_, a) = activity::observe(&c, 6, NOW, &[7; 32]).unwrap();
    assert_eq!(a.recent_paths, None);
    assert_eq!(a.rating, "unknown");
    assert_eq!(a.untracked, None);
}

// Run alone because the adapter counter is process-wide.
#[test]
#[ignore = "run with --ignored --test-threads=1"]
fn compare_git_calls() {
    let (_t, c) = fixture();
    for tracking in [false, true] {
        if tracking {
            git(
                &c.path,
                &["update-ref", "refs/remotes/example/main", "HEAD"],
                OLD,
            )
        }
        let start = discovery::git_invocations();
        let separate = discovery::signals(&c.path, &[7; 32]);
        let former = assess(&c, 6, NOW).unwrap();
        let mid = discovery::git_invocations();
        let (signals, activity) = activity::observe(&c, 6, NOW, &[7; 32]).unwrap();
        let end = discovery::git_invocations();
        assert_eq!(separate.local_commits, signals.local_commits);
        assert_eq!(former.last_commit, activity.last_commit);
        assert_eq!(former.detached, activity.detached);
        assert_eq!(former.shallow, activity.shallow);
        eprintln!(
            "tracking {tracking}, separate {}, combined {}",
            mid - start,
            end - mid
        );
        assert!(end - mid < mid - start);
    }
}

fn unborn() -> (tempfile::TempDir, Candidate) {
    let temp = tempfile::tempdir_in(model::fixture_base()).unwrap();
    git(temp.path(), &["init", "-q", "-b", "new"], OLD);
    let candidate = Candidate {
        id: identity(temp.path()).unwrap(),
        path: temp.path().to_owned(),
        ..Default::default()
    };
    assert!(!candidate.path.join(".git/index").exists());
    (temp, candidate)
}

fn set_folder_date(dir: &Path, seconds: u64) {
    #[cfg(windows)]
    let handle = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
        };
        fs::File::options()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)
            .unwrap()
    };
    #[cfg(not(windows))]
    let handle = fs::File::open(dir).unwrap();
    handle
        .set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

#[test]
fn empty_checkout_age_is_a_limited_estimate_not_a_write() {
    let (_temp, c) = unborn();
    set_folder_date(&c.path, OLD);
    let (signals, a) = activity::observe(&c, 6, NOW, &[8; 32]).unwrap();
    assert_eq!(a.folder_modified, Some(OLD as i64), "{a:?}");
    assert_eq!(
        (a.last_commit, a.last_write, a.recent_paths),
        (None, None, Some(0))
    );
    assert_eq!(a.rating, "review");
    assert_eq!(a.confidence, "limited");
    assert_eq!(a.staged, Some(false));
    assert_eq!(a.untracked, Some(false));
    assert_eq!(signals.local_commits, Some(0));
    assert!(a.notes.iter().any(|s| s.contains("limited age estimate")));
    assert!(!c.path.join(".git/index").exists());
    set_folder_date(&c.path, NOW as u64 + 100);
    assert_eq!(assess(&c, 6, NOW).unwrap().folder_modified, None);
}

#[test]
fn uncommitted_source_dates_take_precedence_even_without_an_index() {
    let (_temp, c) = unborn();
    write(&c.path, "first.rs", "old", OLD);
    set_folder_date(&c.path, NOW as u64);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.last_write, Some(OLD as i64));
    assert_eq!(a.last_commit, None);
    assert_eq!(a.folder_modified, None);
    assert_eq!(a.untracked, Some(true));
    assert_eq!(a.recent_paths, Some(0));
    assert_eq!(a.rating, "review");
    assert!(!c.path.join(".git/index").exists());
    git(&c.path, &["add", "first.rs"], OLD);
    write(&c.path, "new.rs", "recent", NOW as u64);
    set_folder_date(&c.path, OLD);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.staged, Some(true));
    assert_eq!(a.last_write, Some(NOW));
    assert_eq!(a.recent_paths, Some(1));
    assert_eq!(a.folder_modified, None);
    assert_eq!(a.rating, "review");
}

#[test]
fn ignored_files_do_not_create_dates_and_partial_paths_cannot_use_folder_dates() {
    let (_temp, c) = unborn();
    write(&c.path, ".gitignore", "ignored.rs\n", OLD);
    write(&c.path, "ignored.rs", "build", NOW as u64);
    set_folder_date(&c.path, OLD);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.ignored, Some(true));
    assert_eq!((a.last_write, a.folder_modified), (None, Some(OLD as i64)));
    assert!(!c.path.join(".git/index").exists());
    fs::create_dir(c.path.join("nested")).unwrap();
    git(&c.path.join("nested"), &["init", "-q"], OLD);
    set_folder_date(&c.path, OLD);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.recent_paths, None);
    assert_eq!(a.folder_modified, None);
    assert_eq!(a.rating, "unknown");
}

#[test]
fn unborn_head_does_not_hide_recent_history_on_another_branch() {
    let (_temp, c) = fixture();
    git(
        &c.path,
        &["commit", "--allow-empty", "-qm", "newer"],
        NOW as u64,
    );
    git(&c.path, &["symbolic-ref", "HEAD", "refs/heads/unborn"], OLD);
    let a = assess(&c, 6, NOW).unwrap();
    assert_eq!(a.last_commit, Some(NOW), "{a:?}");
    assert_eq!(a.last_write, Some(OLD as i64));
    assert_eq!(a.recent_paths, Some(0));
    assert_eq!(a.folder_modified, None);
    assert_eq!(a.rating, "review");
}
