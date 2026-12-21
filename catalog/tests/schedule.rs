//! When background work runs: watcher batches, pending marks, scheduled
//! passes and restarts, measured on disposable real-Git fixtures. Each
//! scenario reports trigger counts, cache misses with reasons, walks, Git
//! launches and wall time with waiting separated from work.
#![cfg(windows)]
use catalog::{Catalog, TriggerMetrics, Watcher};
use model::*;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// Scheduled pass interval used by these tests (`PA_SCHEDULE_EVERY_MS`).
fn every_ms() -> u64 {
    std::env::var("PA_SCHEDULE_EVERY_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8000)
}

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

/// A committed project with npm output, Cargo output and nested sources.
fn project(path: &Path, packages: usize) {
    fs::create_dir_all(path.join("node_modules/demo")).unwrap();
    fs::create_dir_all(path.join("src/a/b")).unwrap();
    fs::create_dir_all(path.join("target/debug")).unwrap();
    fs::write(path.join("README.md"), "# Synthetic").unwrap();
    fs::write(path.join("package.json"), r#"{"name":"synthetic"}"#).unwrap();
    fs::write(path.join("src/a/b/file.rs"), "fn a() {}").unwrap();
    fs::write(path.join("node_modules/demo/index.js"), "export default 1").unwrap();
    fs::write(path.join("target/debug/app.bin"), [0u8; 64]).unwrap();
    for n in 0..packages {
        let pkg = path.join(format!("node_modules/pkg{n}"));
        fs::create_dir(&pkg).unwrap();
        for file in 0..100 {
            fs::write(pkg.join(format!("{file}.js")), b"test").unwrap();
        }
    }
    fs::write(path.join(".gitignore"), "/node_modules/\n/target/\n").unwrap();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["add", "."]);
    git(path, &["commit", "-qm", "baseline"]);
}

#[derive(Clone, Copy, Default)]
struct Totals {
    measured: u64,
    reused: u64,
    changed: u64,
    reported: u64,
    expired: u64,
}

#[derive(Clone, Default)]
struct Snap {
    t: TriggerMetrics,
    git: u64,
    kinds: Totals,
    scan_ms: u64,
    events: u64,
    pending: u64,
}

struct Rig {
    temp: tempfile::TempDir,
    cat: Catalog,
    root: PathBuf,
    ids: Vec<(PathBuf, String)>,
    watcher: Option<Watcher>,
    changed: Option<mpsc::Receiver<Vec<String>>>,
    scan_ms: Arc<AtomicU64>,
    events: Arc<AtomicU64>,
    pending: Arc<AtomicU64>,
}

impl Rig {
    fn new(count: usize, big: bool, single: bool) -> Rig {
        let temp = tempfile::tempdir_in(fixture_base()).unwrap();
        let root = temp.path().join("work");
        if single {
            project(&root, 0);
        } else {
            for n in 0..count {
                project(
                    &root.join(format!("group{}/app{n}", n % 5)),
                    if big && n == 0 { 400 } else { 0 },
                );
            }
        }
        let cat = Catalog::at(temp.path().join("state")).unwrap();
        cat.add(root.clone(), true, !single).unwrap();
        cat.scan(None, false, &|_| {}).unwrap();
        let mut rig = Rig {
            cat,
            root,
            ids: vec![],
            watcher: None,
            changed: None,
            scan_ms: Arc::default(),
            events: Arc::default(),
            pending: Arc::default(),
            temp,
        };
        rig.list();
        // The first measurement, as the app's initial pass does.
        for (_, id) in &rig.ids {
            rig.cat.observe(id, 12).unwrap();
            rig.cat.output_bytes(id, || false).unwrap();
        }
        rig
    }

    fn list(&mut self) {
        let mut ids: Vec<_> = self
            .cat
            .search(Query::default())
            .unwrap()
            .into_iter()
            .map(|r| (r.candidate.path, r.candidate.id))
            .collect();
        ids.sort();
        self.ids = ids;
    }

    fn id(&self, n: usize) -> (&Path, &str) {
        let suffix = format!("app{n}");
        let (p, id) = self
            .ids
            .iter()
            .find(|(p, _)| p.ends_with(&suffix) || (n == 0 && self.ids.len() == 1))
            .unwrap();
        (p, id)
    }

    fn watch(&mut self) {
        let (tx, rx) = mpsc::channel();
        let scan_ms = self.scan_ms.clone();
        let events = self.events.clone();
        let pending = self.pending.clone();
        let watcher = self
            .cat
            .watch_scheduled(
                Arc::new(move |e| {
                    events.fetch_add(1, Ordering::Relaxed);
                    if e.outcome != ScanOutcome::Scanning {
                        scan_ms.fetch_add(e.counters.total_ms, Ordering::Relaxed);
                    }
                }),
                Arc::new(move |ids| {
                    let _ = tx.send(ids);
                }),
                Arc::new(move |ids| {
                    pending.fetch_add(ids.len() as u64, Ordering::Relaxed);
                }),
            )
            .unwrap();
        self.watcher = Some(watcher);
        self.changed = Some(rx);
        // Let the worker attach its watches.
        std::thread::sleep(Duration::from_millis(900));
    }

    fn snap(&self) -> Snap {
        let m = self.cat.analysis_metrics().unwrap();
        let mut kinds = Totals::default();
        for k in m.kinds.values() {
            kinds.measured += k.measured;
            kinds.reused += k.reused;
            kinds.changed += k.changed;
            kinds.reported += k.reported;
            kinds.expired += k.expired;
        }
        Snap {
            t: m.triggers,
            git: m.git_calls,
            kinds,
            scan_ms: self.scan_ms.load(Ordering::Relaxed),
            events: self.events.load(Ordering::Relaxed),
            pending: self.pending.load(Ordering::Relaxed),
        }
    }

    /// The app's response to `changed`: check activity and measure sizes.
    fn measure(&self, ids: &[String]) -> Duration {
        let start = Instant::now();
        for id in ids {
            let _ = self.cat.observe(id, 12);
            let _ = self.cat.output_bytes(id, || false);
        }
        start.elapsed()
    }

    /// Run `action`, then answer `changed` callbacks as the app would until
    /// one scheduled pass has completed and nothing moved for 1.5 s.
    fn scenario(&mut self, name: &str, action: impl FnOnce(&Rig)) -> Row {
        let before = self.snap();
        let start = Instant::now();
        action(self);
        let act = start.elapsed();
        // Count only a pass that starts after the last write settled.
        std::thread::sleep(Duration::from_millis(600));
        let passes = self.snap().t.passes;
        let mut work = Duration::ZERO;
        let mut first: Option<Duration> = None;
        let mut quiet = Instant::now();
        let mut last = self.snap();
        let deadline = Instant::now() + Duration::from_millis(every_ms() * 3 + 20_000);
        let mut name = name.to_string();
        loop {
            if Instant::now() >= deadline {
                name.push_str(" (never quiet)");
                break;
            }
            if let Ok(ids) = self
                .changed
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_millis(100))
            {
                first.get_or_insert(start.elapsed());
                work += self.measure(&ids);
                quiet = Instant::now();
            }
            let now = self.snap();
            let moved = |s: &Snap| {
                (
                    s.t.root_scans,
                    s.t.refreshes,
                    s.t.batches,
                    s.git,
                    s.events,
                    s.t.passes,
                )
            };
            if moved(&now) != moved(&last) {
                quiet = Instant::now();
            }
            last = now;
            if last.t.passes > passes && quiet.elapsed() >= Duration::from_millis(1500) {
                break;
            }
        }
        let wall = start.elapsed() - Duration::from_millis(1500);
        Row::new(&name, &before, &last, wall, act, work, first)
    }
}

struct Row(String);

impl Row {
    fn new(
        name: &str,
        a: &Snap,
        b: &Snap,
        wall: Duration,
        act: Duration,
        work: Duration,
        first: Option<Duration>,
    ) -> Row {
        let (x, y) = (&a.t, &b.t);
        let scan = Duration::from_millis(b.scan_ms - a.scan_ms);
        let busy = work + scan + act;
        Row(format!(
            "| {name} | {} | {} | {} | {} | {} | {}/{}/{}/{}/{} | {} | {} | {}+{} | {}/{} | {} | {}/{}/{} | {} | {} | {} | {} | {:.1} | {:.1} | {:.1} | {} |",
            y.batches - x.batches,
            y.marked - x.marked,
            y.emits - x.emits,
            y.emitted - x.emitted,
            y.refreshes - x.refreshes,
            y.scans_outside - x.scans_outside,
            y.scans_reconcile - x.scans_reconcile,
            y.scans_lost - x.scans_lost,
            y.scans_offline - x.scans_offline,
            y.scans_reconnect - x.scans_reconnect,
            y.root_scans - x.root_scans,
            y.walked_dirs - x.walked_dirs,
            y.stamps_fresh - x.stamps_fresh,
            y.stamps_cached - x.stamps_cached,
            b.kinds.measured - a.kinds.measured,
            b.kinds.reused - a.kinds.reused,
            y.unreported - x.unreported,
            b.kinds.changed - a.kinds.changed,
            b.kinds.reported - a.kinds.reported,
            b.kinds.expired - a.kinds.expired,
            y.gaps - x.gaps,
            y.passes - x.passes,
            y.pass_ms - x.pass_ms,
            b.git - a.git,
            wall.as_secs_f64(),
            busy.as_secs_f64(),
            wall.saturating_sub(busy).as_secs_f64(),
            first.map_or("-".into(), |f| format!("{:.1}", f.as_secs_f64())),
        ))
    }
}

const HEADER: &str = "| scenario | batches | marked | emits | ids | refresh | scans out/rec/lost/off/recon | roots | dirs | stamps fresh+cached | measured/reused | unreported | miss changed/reported/expired | gaps | passes | pass ms | git | wall s | work s | wait s | first emit s |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|";

static SERIAL: Mutex<()> = Mutex::new(());

fn setup() -> std::sync::MutexGuard<'static, ()> {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("PROJECTARIUM_RECONCILE_MS", every_ms().to_string());
    // Keep the production ratio of the rescan gap to the pass (180 s : 900 s).
    std::env::set_var("PROJECTARIUM_RESCAN_GAP_MS", (every_ms() / 5).to_string());
    guard
}

fn report(rows: &[Row]) {
    eprintln!("{HEADER}");
    for r in rows {
        eprintln!("{}", r.0);
    }
}

fn write_burst(dir: &Path, count: usize) {
    fs::create_dir_all(dir).unwrap();
    for n in 0..count {
        fs::write(dir.join(format!("burst{}.txt", n % 20)), n.to_string()).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The 51-project scenario table. Run with `--ignored --nocapture`.
#[test]
#[ignore = "51 disposable Git checkouts and a 40,000-file dependency tree"]
fn schedule_speed() {
    let _serial = setup();
    let start = Instant::now();
    let mut rig = Rig::new(51, true, false);
    eprintln!("fixture {:?}", start.elapsed());
    let mut rows = vec![];
    rig.watch();
    rows.push(rig.scenario("idle through a scheduled pass", |_| {}));
    rows.push(rig.scenario("burst of 200 writes in one project", |r| {
        write_burst(&r.id(1).0.join("src"), 200)
    }));
    rows.push(rig.scenario("one nested edit", |r| {
        fs::write(r.id(2).0.join("src/a/b/file.rs"), "fn edited() {}").unwrap()
    }));
    rows.push(rig.scenario("writes in target and node_modules", |r| {
        let p = r.id(3).0;
        write_burst(&p.join("target/debug"), 25);
        write_burst(&p.join("node_modules/demo"), 25);
    }));
    rows.push(rig.scenario("commit in one project", |r| {
        let p = r.id(4).0;
        fs::write(p.join("src/a/b/file.rs"), "fn committed() {}").unwrap();
        git(p, &["commit", "-qam", "edit"]);
    }));
    rows.push(rig.scenario("40,000-file node_modules removed", |r| {
        fs::remove_dir_all(r.id(0).0.join("node_modules")).unwrap()
    }));
    rows.push(rig.scenario("new project cloned into the root", |r| {
        project(&r.root.join("group0/new"), 0)
    }));
    rows.push(rig.scenario("lost events", |r| {
        r.watcher.as_ref().unwrap().simulate_lost_events()
    }));
    rows.push(
        rig.scenario("external hard link written outside the root", |r| {
            let outside = r.temp.path().join("outside");
            fs::create_dir_all(&outside).unwrap();
            let link = outside.join("linked.rs");
            fs::hard_link(r.id(5).0.join("src/a/b/file.rs"), &link).unwrap();
            std::thread::sleep(Duration::from_millis(600));
            fs::write(&link, "fn through_the_other_name() { /* longer */ }").unwrap();
        }),
    );
    rows.push(rig.scenario("idle again", |_| {}));
    // Offline change, then restart.
    rig.watcher = None;
    std::thread::sleep(Duration::from_millis(300));
    fs::write(rig.id(6).0.join("src/a/b/file.rs"), "fn offline() {}").unwrap();
    let state = rig.temp.path().join("state");
    rig.cat = Catalog::at(state.clone()).unwrap();
    let before = rig.snap();
    let clock = Instant::now();
    let report_ = rig.cat.catch_up(&|_| {}).unwrap();
    let work = rig.measure(&report_.changed);
    let after = rig.snap();
    rows.push(Row::new(
        "restart after an offline edit (catch_up)",
        &before,
        &after,
        clock.elapsed(),
        Duration::ZERO,
        clock.elapsed(),
        None,
    ));
    eprintln!(
        "catch_up changed {} rescanned {} ms {} (measure {:?})",
        report_.changed.len(),
        report_.rescanned.len(),
        report_.ms,
        work
    );
    report(&rows);
}

/// One checkout configured as the root, without nested discovery.
#[test]
#[ignore = "timing table for a single checkout root"]
fn single_checkout_schedule() {
    let _serial = setup();
    let mut rig = Rig::new(1, false, true);
    rig.watch();
    let rows = vec![
        rig.scenario("single root idle", |_| {}),
        rig.scenario("single root nested edit", |r| {
            fs::write(r.root.join("src/a/b/file.rs"), "fn edited() {}").unwrap()
        }),
    ];
    report(&rows);
}

/// A small committed fixture: two projects, measured once, under watch
/// with a scheduled pass every `every` ms.
fn small(every: u64) -> Rig {
    std::env::set_var("PROJECTARIUM_RECONCILE_MS", every.to_string());
    let mut rig = Rig::new(2, false, false);
    rig.watch();
    rig
}

fn wait_for(rx: &mpsc::Receiver<Vec<String>>, ms: u64) -> Option<Vec<String>> {
    rx.recv_timeout(Duration::from_millis(ms)).ok()
}

#[test]
fn edits_are_marked_pending_and_measured_once_at_the_scheduled_pass() {
    let _serial = setup();
    let rig = small(6000);
    let (app, id) = rig.id(1);
    let (app, id) = (app.to_owned(), id.to_owned());
    let before = rig.snap();
    write_burst(&app.join("src"), 60);
    fs::write(app.join("src/a/b/file.rs"), "fn nested() {}").unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    let marked = rig.snap();
    // Marked pending at once; nothing measured, walked or launched.
    assert_eq!(rig.cat.pending().unwrap().len(), 1);
    assert_eq!(rig.cat.pending().unwrap()[0].id, id);
    assert!(marked.pending >= 1);
    assert_eq!(marked.t.refreshes, before.t.refreshes);
    assert_eq!(marked.t.root_scans, before.t.root_scans);
    assert_eq!(marked.git, before.git);
    let rx = rig.changed.as_ref().unwrap();
    assert!(
        wait_for(rx, 100).is_none(),
        "no measurement before the pass"
    );
    let ids = wait_for(rx, 12_000).expect("scheduled pass");
    assert_eq!(ids, vec![id.clone()]);
    assert!(rig.cat.pending().unwrap().is_empty());
    let after = rig.snap();
    assert_eq!(after.t.refreshes, before.t.refreshes);
    assert_eq!(after.t.root_scans, before.t.root_scans);
    assert_eq!(after.t.gaps, before.t.gaps, "no unreported change");
    assert_eq!(after.git, before.git, "the pass itself runs no Git");
    // The app measures the returned project once: both kinds again.
    rig.measure(&ids);
    let measured = rig.snap();
    assert_eq!(measured.kinds.measured - after.kinds.measured, 2);
    assert_eq!(measured.kinds.reused, after.kinds.reused);
    // Nothing else follows: our own measurement causes no new marks.
    assert!(wait_for(rx, 7000).is_none());
    assert!(rig.cat.pending().unwrap().is_empty());
}

#[test]
fn a_change_the_watcher_missed_is_found_by_the_pass() {
    let _serial = setup();
    std::env::set_var("PROJECTARIUM_RECONCILE_MS", "3000");
    let mut rig = Rig::new(2, false, false);
    let id = rig.id(0).1.to_owned();
    // Changed while nothing watched, and no catch_up: only the pass can see it.
    fs::write(rig.id(0).0.join("src/a/b/file.rs"), "fn missed() {}").unwrap();
    rig.watch();
    let before = rig.snap();
    let ids = wait_for(rig.changed.as_ref().unwrap(), 10_000).expect("pass");
    assert_eq!(ids, vec![id]);
    let after = rig.snap();
    assert_eq!(after.t.unreported - before.t.unreported, 1);
    assert_eq!(after.t.gaps - before.t.gaps, 1, "review evidence forgotten");
    assert_eq!(after.t.refreshes - before.t.refreshes, 1);
    assert_eq!(after.t.root_scans, before.t.root_scans);
}

#[test]
fn a_new_project_is_listed_before_the_pass() {
    let _serial = setup();
    std::env::set_var("PROJECTARIUM_RECONCILE_MS", "600000");
    let rig = small(600_000);
    project(&rig.root.join("group0/fresh"), 0);
    let deadline = Instant::now() + Duration::from_secs(10);
    while rig.cat.search(Query::default()).unwrap().len() != 3 {
        assert!(Instant::now() < deadline, "new project not listed");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(rig.snap().t.scans_outside >= 1);
}

#[test]
fn lost_events_reconcile_without_a_full_scan() {
    let _serial = setup();
    let rig = small(600_000);
    let before = rig.snap();
    rig.watcher.as_ref().unwrap().simulate_lost_events();
    let deadline = Instant::now() + Duration::from_secs(10);
    while rig.snap().t.scans_lost == before.t.scans_lost {
        assert!(Instant::now() < deadline, "no reconciliation");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(500));
    let after = rig.snap();
    assert!(
        after.t.gaps > before.t.gaps,
        "coverage loss forgets evidence"
    );
    assert_eq!(after.t.root_scans, before.t.root_scans);
    assert_eq!(after.git, before.git);
}

#[test]
fn pending_marks_survive_a_restart_and_are_reconciled_once() {
    let _serial = setup();
    std::env::set_var("PROJECTARIUM_RECONCILE_MS", "600000");
    let mut rig = Rig::new(2, false, false);
    let id = rig.id(1).1.to_owned();
    rig.cat
        .mark_pending(std::slice::from_ref(&id), "metadata")
        .unwrap();
    let state = rig.temp.path().join("state");
    rig.cat = Catalog::at(state.clone()).unwrap();
    let before = rig.snap();
    // A restarted session does not reuse saved analysis for a pending project.
    rig.measure(std::slice::from_ref(&id));
    assert_eq!(rig.snap().kinds.reported - before.kinds.reported, 2);
    let first = rig.cat.catch_up(&|_| {}).unwrap();
    assert_eq!(first.changed, vec![id.clone()]);
    assert!(rig.cat.pending().unwrap().is_empty());
    assert_eq!(rig.snap().t.refreshes - before.t.refreshes, 1);
    let second = Catalog::at(state).unwrap().catch_up(&|_| {}).unwrap();
    assert!(second.changed.is_empty(), "{second:?}");
}

#[test]
fn explicit_pending_check_runs_now_and_drops_gone_projects() {
    let _serial = setup();
    std::env::set_var("PROJECTARIUM_RECONCILE_MS", "600000");
    let rig = Rig::new(3, false, false);
    let (kept, gone) = (rig.id(0).1.to_owned(), rig.id(1).1.to_owned());
    rig.cat
        .mark_pending(&[kept.clone(), gone.clone()], "changed")
        .unwrap();
    rig.cat
        .mark_pending(std::slice::from_ref(&gone), "metadata")
        .unwrap();
    fs::remove_dir_all(rig.id(1).0).unwrap();
    let ids = rig.cat.run_pending(&|_| {}).unwrap();
    assert_eq!(ids, vec![kept]);
    assert!(rig.cat.pending().unwrap().is_empty());
    assert_eq!(rig.cat.search(Query::default()).unwrap().len(), 2);
}

/// PA-I72: after Projectarium's own cleanup is measured again, the "changed"
/// marks its deletions caused are dropped, so the next pass does not check
/// the project a second time. README, license and Git marks stay.
#[test]
fn own_cleanup_marks_are_settled_once_measured() {
    let _serial = setup();
    std::env::set_var("PROJECTARIUM_RECONCILE_MS", "600000");
    let rig = Rig::new(3, false, false);
    let (a, b, c) = (
        rig.id(0).1.to_owned(),
        rig.id(1).1.to_owned(),
        rig.id(2).1.to_owned(),
    );
    rig.cat
        .mark_pending(&[a.clone(), c.clone()], "changed")
        .unwrap();
    rig.cat
        .mark_pending(std::slice::from_ref(&b), "metadata")
        .unwrap();
    rig.cat.settle_own_changes(&[a.clone(), b.clone()]).unwrap();
    let left: Vec<String> = rig
        .cat
        .pending()
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert!(!left.contains(&a), "{left:?}");
    assert!(left.contains(&b) && left.contains(&c), "{left:?}");
}
