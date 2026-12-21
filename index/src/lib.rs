use model::*;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
mod metadata;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
// Every connection waits for a concurrent writer instead of failing at once
// with "database is locked": scans, background checks, the watcher and the
// CLI share one catalog file.
const BUSY: std::time::Duration = std::time::Duration::from_secs(15);
fn open(path: &Path) -> Res<Connection> {
    let db = Connection::open(path).map_err(err)?;
    db.busy_timeout(BUSY).map_err(err)?;
    db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
    Ok(db)
}
fn reader(db: &Path) -> Res<Connection> {
    let c =
        Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    c.busy_timeout(BUSY).map_err(err)?;
    Ok(c)
}
pub fn init(db: &Path) -> Res<()> {
    let mut c = open(db)?;
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    // Reopening the CLI for a search must not acquire the migration writer lock.
    if version == 1 {
        return Ok(());
    }
    if version > 1 {
        return Err("This catalog needs a newer Projectarium version".into());
    }
    c.execute_batch("PRAGMA journal_mode=WAL;").map_err(err)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute_batch(include_str!("../schema.sql"))
        .map_err(err)?;
    tx.commit().map_err(err)
}

pub fn states(db: &Path, roots: &[Root]) -> Res<Vec<RootState>> {
    let c = reader(db)?;
    roots
        .iter()
        .map(|root| {
            let record = c
                .query_row(
                    "SELECT event,generation FROM scans WHERE root=?",
                    [&root.id],
                    |row| Ok((row.get::<_, String>(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(err)?;
            let (mut last, generation) = match record {
                Some((s, g)) => (serde_json::from_str(&s).map_err(err)?, g),
                None => (
                    ScanEvent {
                        root: root.id.clone(),
                        ..Default::default()
                    },
                    0,
                ),
            };
            if last.outcome == ScanOutcome::Scanning {
                last.outcome = ScanOutcome::Stale;
            }
            Ok(RootState {
                root: root.clone(),
                last,
                generation,
            })
        })
        .collect()
}

fn record(c: &Connection, event: &ScanEvent) -> Res<()> {
    let complete = event.outcome == ScanOutcome::Complete;
    let json = serde_json::to_string(event).map_err(err)?;
    if event.outcome == ScanOutcome::Scanning {
        // A refresh in progress does not make the last confirmed snapshot
        // stale. Only a root that was unavailable stays stale meanwhile.
        c.execute(
            "INSERT INTO scans VALUES (?1,?2,1,0) ON CONFLICT(root) DO UPDATE SET event=?2,
            fresh=CASE WHEN json_extract(event,'$.outcome')='unavailable' THEN 0 ELSE fresh END",
            params![event.root, json],
        )
        .map_err(err)?;
        return Ok(());
    }
    // A pass that stopped early still confirms what it checked: projects
    // checked before it started are stale (see `query`).
    let fresh = complete
        || (event.started > 0
            && matches!(event.outcome, ScanOutcome::Partial | ScanOutcome::Canceled));
    c.execute(
        "INSERT INTO scans VALUES (?1,?2,?3,?4)
      ON CONFLICT(root) DO UPDATE SET event=?2,fresh=?3,generation=generation+?4",
        params![event.root, json, fresh, complete],
    )
    .map_err(err)?;
    Ok(())
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
pub fn mark(db: &Path, event: &ScanEvent) -> Res<()> {
    record(&open(db)?, event)
}
fn prune(c: &Connection) -> Res<()> {
    c.execute("DELETE FROM projects WHERE NOT EXISTS(SELECT 1 FROM membership m WHERE m.checkout=projects.checkout)",[]).map_err(err)?;
    Ok(())
}
pub fn forget(db: &Path, id: &str) -> Res<()> {
    let mut c = open(db)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute("DELETE FROM scans WHERE root=?", [id])
        .map_err(err)?;
    prune(&tx)?;
    tx.commit().map_err(err)
}

// Stage one root inside a WAL transaction. Readers continue to see the last published snapshot.
pub fn publish(
    db: &Path,
    root: &Root,
    batch: Batch,
    force: bool,
    cancel: &AtomicBool,
    progress: &Progress<'_>,
) -> Res<ScanEvent> {
    let mut event = batch.event;
    event.root = root.id.clone();
    if event.started == 0 {
        event.started = now();
    }
    let mut c = open(db)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    if matches!(event.outcome, ScanOutcome::Complete | ScanOutcome::Partial) {
        // Keep previous membership until every candidate has been checked.
        tx.execute("CREATE TEMP TABLE seen(checkout TEXT PRIMARY KEY)", [])
            .map_err(err)?;
        for (n, item) in batch.projects.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if n % 16 == 0 {
                progress(ScanEvent {
                    outcome: ScanOutcome::Scanning,
                    ..event.clone()
                });
            }
            if !item.path.starts_with(&root.path) || !metadata::safe(item) {
                event.outcome = ScanOutcome::Partial;
                event.message = "Project changed or became unavailable during refresh".into();
                continue;
            }
            if !upsert(&tx, item, force, &mut event.counters)? {
                event.outcome = ScanOutcome::Partial;
                event.message = "README unavailable during refresh".into();
                continue;
            }
            tx.execute("INSERT OR IGNORE INTO seen VALUES (?)", [&item.id])
                .map_err(err)?;
        }
    }
    if cancel.load(Ordering::Relaxed) {
        event.outcome = ScanOutcome::Canceled;
    }
    if matches!(event.outcome, ScanOutcome::Complete | ScanOutcome::Partial) {
        record(&tx, &event)?;
        tx.execute(
            "INSERT OR IGNORE INTO membership SELECT ?,checkout FROM seen",
            [&root.id],
        )
        .map_err(err)?;
        if event.outcome == ScanOutcome::Complete {
            tx.execute(
                "DELETE FROM membership WHERE root=? AND checkout NOT IN seen",
                [&root.id],
            )
            .map_err(err)?;
            prune(&tx)?;
        }
        tx.commit().map_err(err)?;
    } else {
        tx.rollback().map_err(err)?;
        record(&c, &event)?;
    }
    Ok(event)
}

/// Publishes projects while discovery is still running, in short
/// transactions, so a first scan shows results as they are found. Previous
/// membership is pruned only when the whole pass completes.
pub struct Publisher {
    c: Connection,
    root: Root,
    force: bool,
    partial: Option<String>,
    counters: Counters,
    started: i64,
    publish: std::time::Duration,
    walked: Vec<(std::path::PathBuf, i64)>,
}

impl Publisher {
    pub fn begin(db: &Path, root: &Root, force: bool, started: i64) -> Res<Self> {
        let c = open(db)?;
        c.busy_timeout(std::time::Duration::from_secs(10))
            .map_err(err)?;
        c.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS seen(checkout TEXT PRIMARY KEY); DELETE FROM seen;",
        )
        .map_err(err)?;
        Ok(Self {
            c,
            root: root.clone(),
            force,
            partial: None,
            counters: Counters::default(),
            started,
            publish: Default::default(),
            walked: Vec::new(),
        })
    }
    /// Folders the pass listed, saved when it finishes complete.
    pub fn set_walked(&mut self, walked: Vec<(std::path::PathBuf, i64)>) {
        self.walked = walked;
    }
    pub fn counters(&self) -> &Counters {
        &self.counters
    }
    /// Projects published so far in this pass.
    pub fn published(&self) -> u64 {
        self.c
            .query_row("SELECT count(*) FROM seen", [], |r| r.get::<_, i64>(0))
            .map_or(0, |n| n as u64)
    }
    pub fn add(&mut self, items: &[Candidate], cancel: &AtomicBool) -> Res<()> {
        let clock = std::time::Instant::now();
        let tx = self
            .c
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        for item in items {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if !item.path.starts_with(&self.root.path) || !metadata::safe(item) {
                self.partial = Some("Project changed or became unavailable during refresh".into());
                continue;
            }
            if !upsert(&tx, item, self.force, &mut self.counters)? {
                self.partial = Some("README unavailable during refresh".into());
                continue;
            }
            tx.execute("INSERT OR IGNORE INTO seen VALUES (?)", [&item.id])
                .map_err(err)?;
            tx.execute(
                "INSERT OR IGNORE INTO membership VALUES (?,?)",
                [&self.root.id, &item.id],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        self.publish += clock.elapsed();
        Ok(())
    }
    /// Record the pass. `found` is the discovery result for the whole root.
    pub fn finish(mut self, found: ScanEvent, cancel: &AtomicBool) -> Res<ScanEvent> {
        let clock = std::time::Instant::now();
        let mut event = found;
        event.root = self.root.id.clone();
        event.started = self.started;
        event.counters.bytes += self.counters.bytes;
        event.counters.readmes += self.counters.readmes;
        if cancel.load(Ordering::Relaxed) {
            event.outcome = ScanOutcome::Canceled;
        }
        if let (ScanOutcome::Complete, Some(message)) = (event.outcome, self.partial.take()) {
            event.outcome = ScanOutcome::Partial;
            event.message = message;
        }
        let tx = self
            .c
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        if event.outcome == ScanOutcome::Complete {
            tx.execute(
                "DELETE FROM membership WHERE root=? AND checkout NOT IN seen",
                [&self.root.id],
            )
            .map_err(err)?;
            prune(&tx)?;
            walked_table(&tx)?;
            tx.execute("DELETE FROM walked WHERE root=?", [&self.root.id])
                .map_err(err)?;
            let mut insert = tx
                .prepare_cached("INSERT OR REPLACE INTO walked VALUES(?,?,?)")
                .map_err(err)?;
            for (path, ms) in &self.walked {
                insert
                    .execute(params![self.root.id, path.to_string_lossy(), ms])
                    .map_err(err)?;
            }
            drop(insert);
        }
        if !matches!(
            event.outcome,
            ScanOutcome::Complete | ScanOutcome::Partial | ScanOutcome::Canceled
        ) {
            // Nothing below an unavailable root is confirmed.
            event.started = 0;
        }
        event.counters.publish_ms = (self.publish + clock.elapsed()).as_millis() as u64;
        record(&tx, &event)?;
        tx.commit().map_err(err)?;
        Ok(event)
    }
}

struct Prior {
    readme: String,
    licenses: String,
    title: String,
    preview: String,
    truncated: bool,
    license: String,
    evidence: String,
    names: String,
}

fn upsert(c: &Connection, item: &Candidate, force: bool, counters: &mut Counters) -> Res<bool> {
    let mut lookup=c.prepare_cached("SELECT readme_stamp,license_stamp,title,preview,truncated,license,evidence,names FROM projects WHERE checkout=?").map_err(err)?;
    let old = lookup
        .query_row([&item.id], |r| {
            Ok(Prior {
                readme: r.get(0)?,
                licenses: r.get(1)?,
                title: r.get(2)?,
                preview: r.get(3)?,
                truncated: r.get(4)?,
                license: r.get(5)?,
                evidence: r.get(6)?,
                names: r.get(7)?,
            })
        })
        .optional()
        .map_err(err)?;
    let prior = old.as_ref().filter(|_| !force);
    let docs = metadata::documents(&item.path);
    let (readme, license_stamp) = docs.stamps();
    let (heading, preview, truncated, body) =
        if let Some(prev) = prior.filter(|p| !readme.is_empty() && readme == p.readme) {
            (
                prev.title.clone(),
                prev.preview.clone(),
                prev.truncated,
                None,
            )
        } else {
            let Ok((body, truncated)) = docs.readme(counters) else {
                return Ok(false);
            };
            let heading = body
                .lines()
                .find_map(|line| line.trim().strip_prefix("# "))
                .unwrap_or("")
                .trim()
                .chars()
                .take(200)
                .collect();
            (
                heading,
                body.chars().take(200).collect(),
                truncated,
                Some(body),
            )
        };
    let (license, evidence) = if let Some(prev) =
        prior.filter(|p| !license_stamp.is_empty() && p.licenses == license_stamp)
    {
        (prev.license.clone(), prev.evidence.clone())
    } else {
        docs.license(counters)
    };
    let names = format!("{} {}", item.path.display(), heading).to_lowercase();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_secs() as i64;
    // Retry unknown license observations even on an unchanged timestamp.
    let license_stamp = if license == "unknown" {
        String::new()
    } else {
        license_stamp
    };
    let mut save=c.prepare_cached("INSERT INTO projects(checkout,candidate,title,names,commit_time,first_seen,checked,license,evidence,license_stamp,readme_stamp,truncated,preview)
        VALUES(?1,?2,?3,?4,?5,?6,?6,?7,?8,?9,?10,?11,?12)
        ON CONFLICT(checkout) DO UPDATE SET candidate=?2,title=?3,names=?4,commit_time=?5,checked=?6,license=?7,evidence=?8,license_stamp=?9,readme_stamp=?10,truncated=?11,preview=?12 RETURNING rowid").map_err(err)?;
    let id: i64 = save
        .query_row(
            params![
                item.id,
                serde_json::to_string(item).map_err(err)?,
                heading,
                names,
                item.commit,
                now,
                license,
                evidence,
                license_stamp,
                readme,
                truncated,
                preview
            ],
            |r| r.get(0),
        )
        .map_err(err)?;
    if let Some(body) = body {
        c.prepare_cached("INSERT OR REPLACE INTO contents(rowid,names,body) VALUES(?,?,?)")
            .map_err(err)?
            .execute(params![id, names, body])
            .map_err(err)?;
    } else if old.is_some_and(|p| p.names != names) {
        c.execute(
            "UPDATE contents SET names=? WHERE rowid=?",
            params![names, id],
        )
        .map_err(err)?;
    }
    Ok(true)
}

fn summary(row: &Row<'_>) -> Res<ProjectSummary> {
    let candidate: Candidate =
        serde_json::from_str(&row.get::<_, String>(0).map_err(err)?).map_err(err)?;
    let mut title: String = row.get(1).map_err(err)?;
    if title.is_empty() {
        title = candidate
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    Ok(ProjectSummary {
        candidate,
        title,
        snippet: row
            .get::<_, String>(2)
            .map_err(err)?
            .chars()
            .take(320)
            .collect(),
        license: row.get(3).map_err(err)?,
        license_evidence: row.get(4).map_err(err)?,
        first_seen: row.get(5).map_err(err)?,
        checked: row.get(6).map_err(err)?,
        truncated: row.get(7).map_err(err)?,
        roots: serde_json::from_str(&row.get::<_, String>(8).map_err(err)?).map_err(err)?,
        stale: row.get(9).map_err(err)?,
    })
}
pub fn search(db: &Path, q: &Query) -> Res<Vec<ProjectSummary>> {
    query(&reader(db)?, q, None)
}
fn query(c: &Connection, q: &Query, id: Option<&str>) -> Res<Vec<ProjectSummary>> {
    let text = q.text.trim().to_lowercase();
    let tokens = text
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(24)
        .map(|t| format!("\"{t}\"*"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let mut stmt=c.prepare("WITH hits AS MATERIALIZED (
        SELECT rowid AS rid, snippet(contents,1,'','',' … ',24) AS excerpt, bm25(contents,8,1) AS score
        FROM contents WHERE contents MATCH ?1
    )
    SELECT candidate,title,coalesce(excerpt,preview),license,evidence,first_seen,checked,truncated,
    (SELECT json_group_array(root) FROM membership m WHERE m.checkout=p.checkout),
    EXISTS(SELECT 1 FROM membership m JOIN scans s USING(root) WHERE m.checkout=p.checkout AND (s.fresh=0
        OR (json_extract(s.event,'$.outcome')<>'scanning' AND p.checked<coalesce(json_extract(s.event,'$.started'),0))))
    FROM projects p LEFT JOIN hits ON rid=p.rowid WHERE
    (?2='' OR instr(names,?2)>0 OR rid IS NOT NULL)
    AND (?3 IS NULL OR EXISTS(SELECT 1 FROM membership m WHERE m.checkout=p.checkout AND root=?3))
    AND (?4 IS NULL OR license=?4) AND (?5 IS NULL OR commit_time>=?5) AND (?6 IS NULL OR commit_time<=?6)
    AND (?7 IS NULL OR checkout=?7)
    ORDER BY (instr(names,?2)>0) DESC, score, names, checkout").map_err(err)?;
    let mut rows = stmt
        .query(params![
            if tokens.is_empty() { "\"\"" } else { &tokens },
            text,
            q.root,
            q.license,
            q.since,
            q.until,
            id
        ])
        .map_err(err)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(err)? {
        out.push(summary(row)?);
    }
    Ok(out)
}
pub fn detail(db: &Path, id: &str) -> Res<Detail> {
    let mut c = reader(db)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let project = query(&tx, &Query::default(), Some(id))?
        .pop()
        .ok_or("Project unavailable")?;
    let readme = tx
        .query_row(
            "SELECT body FROM contents c JOIN projects p ON p.rowid=c.rowid WHERE checkout=?",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    Ok(Detail { project, readme })
}

// Background analysis results. A separate table, created on first use, so an
// older build that opens this catalog ignores it.
fn cache(db: &Path) -> Res<Connection> {
    let c = open(db)?;
    c.busy_timeout(std::time::Duration::from_secs(10))
        .map_err(err)?;
    let exists: bool = c
        .query_row(
            "SELECT count(*)>0 FROM sqlite_master WHERE type='table' AND name='analysis'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !exists {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS analysis(checkout TEXT NOT NULL, kind TEXT NOT NULL,
            stamp TEXT NOT NULL, measured INTEGER NOT NULL, ms INTEGER NOT NULL, value TEXT NOT NULL,
            PRIMARY KEY(checkout,kind))",
        )
        .map_err(err)?;
    }
    Ok(c)
}

/// A saved analysis result: its stamp, when it was measured (Unix seconds),
/// how long it took (ms) and the JSON value.
pub struct Cached {
    pub stamp: String,
    pub measured: i64,
    pub ms: u64,
    pub value: String,
}

pub fn cache_get(db: &Path, checkout: &str, kind: &str) -> Res<Option<Cached>> {
    cache(db)?
        .query_row(
            "SELECT stamp,measured,ms,value FROM analysis WHERE checkout=? AND kind=?",
            [checkout, kind],
            |r| {
                Ok(Cached {
                    stamp: r.get(0)?,
                    measured: r.get(1)?,
                    ms: r.get::<_, i64>(2)? as u64,
                    value: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(err)
}

pub fn cache_put(db: &Path, checkout: &str, kind: &str, saved: &Cached) -> Res<()> {
    cache(db)?
        .execute(
            "INSERT OR REPLACE INTO analysis VALUES(?,?,?,?,?,?)",
            params![
                checkout,
                kind,
                saved.stamp,
                saved.measured,
                saved.ms as i64,
                saved.value
            ],
        )
        .map_err(err)?;
    Ok(())
}

/// Drop saved results for these projects, or for every project of a root.
pub fn cache_forget(db: &Path, checkouts: &[String], root: Option<&str>) -> Res<()> {
    let mut c = cache(db)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    for id in checkouts {
        tx.execute("DELETE FROM analysis WHERE checkout=?", [id])
            .map_err(err)?;
    }
    if let Some(root) = root {
        tx.execute(
            "DELETE FROM analysis WHERE checkout IN (SELECT checkout FROM membership WHERE root=?)",
            [root],
        )
        .map_err(err)?;
    }
    // Results for projects no longer in the catalog.
    tx.execute(
        "DELETE FROM analysis WHERE checkout NOT IN (SELECT checkout FROM projects)",
        [],
    )
    .map_err(err)?;
    tx.commit().map_err(err)
}

/// Number of saved results and their summed measuring time, by kind.
pub fn cache_summary(db: &Path) -> Res<Vec<(String, u64, u64)>> {
    let c = cache(db)?;
    let mut stmt = c
        .prepare("SELECT kind,count(*),sum(ms) FROM analysis GROUP BY kind ORDER BY kind")
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? as u64,
                r.get::<_, Option<i64>>(2)?.unwrap_or(0) as u64,
            ))
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

// Folders a complete pass listed outside repositories, with their times.
// A separate table created on first use, like `analysis`.
fn walked_table(c: &Connection) -> Res<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS walked(root TEXT NOT NULL, path TEXT NOT NULL, mtime INTEGER NOT NULL, PRIMARY KEY(root,path))",
    )
    .map_err(err)
}

/// The folders the last complete pass of `root` listed, or None when no
/// complete pass has recorded them yet.
pub fn walked(db: &Path, root: &str) -> Res<Option<Vec<(String, i64)>>> {
    let c = open(db)?;
    walked_table(&c)?;
    let mut q = c
        .prepare("SELECT path,mtime FROM walked WHERE root=?")
        .map_err(err)?;
    let rows = q
        .query_map([root], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok((!rows.is_empty()).then_some(rows))
}

/// Record a walked folder's new time after a change the watcher handled
/// itself, so the next startup does not rescan the root for it. Only
/// folders already recorded are updated.
pub fn touch_walked(db: &Path, path: &str, mtime: i64) -> Res<()> {
    let c = open(db)?;
    walked_table(&c)?;
    c.execute(
        "UPDATE walked SET mtime=? WHERE path=?",
        rusqlite::params![mtime, path],
    )
    .map_err(err)?;
    Ok(())
}

/// Drop projects that no longer exist on disk, without a scan. The caller
/// checked each one's folder identity.
pub fn remove_projects(db: &Path, ids: &[String]) -> Res<()> {
    let mut c = open(db)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    for id in ids {
        tx.execute("DELETE FROM membership WHERE checkout=?", [id])
            .map_err(err)?;
    }
    prune(&tx)?;
    tx.commit().map_err(err)
}

/// The version of the discovery and document rules a root was last fully
/// scanned with; 0 when never recorded.
pub fn rules(db: &Path, root: &str) -> Res<i64> {
    let c = open(db)?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS rules(root TEXT PRIMARY KEY, version INTEGER NOT NULL)",
    )
    .map_err(err)?;
    Ok(
        c.query_row("SELECT version FROM rules WHERE root=?", [root], |r| {
            r.get(0)
        })
        .unwrap_or(0),
    )
}
pub fn set_rules(db: &Path, root: &str, version: i64) -> Res<()> {
    let c = open(db)?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS rules(root TEXT PRIMARY KEY, version INTEGER NOT NULL)",
    )
    .map_err(err)?;
    c.execute(
        "INSERT OR REPLACE INTO rules VALUES (?,?)",
        rusqlite::params![root, version],
    )
    .map_err(err)?;
    Ok(())
}

/// One read snapshot across all projects. Cleanup inventory policy keys and
/// large review payloads do not belong in the startup comparison.
pub fn cache_stamps(db: &Path) -> Res<std::collections::HashMap<CheckoutId, Vec<String>>> {
    let c = cache(db)?;
    let mut q = c
        .prepare("SELECT checkout,stamp FROM analysis WHERE kind NOT LIKE 'cleanup-%'")
        .map_err(err)?;
    let mut result = std::collections::HashMap::<CheckoutId, Vec<String>>::new();
    let mut rows = q.query([]).map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        let stamps = result.entry(row.get(0).map_err(err)?).or_default();
        let stamp = row.get(1).map_err(err)?;
        if !stamps.contains(&stamp) {
            stamps.push(stamp);
        }
    }
    Ok(result)
}

// Projects whose saved activity, sizes or catalog details are out of date and
// wait for the next scheduled or explicit pass. Created on first use, like
// `analysis`, so older catalogs need no migration. A pending mark never
// authorizes an action: reviews and confirmation keep their own live checks.
fn pending_table(c: &Connection) -> Res<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS pending(checkout TEXT PRIMARY KEY, since INTEGER NOT NULL, latest INTEGER NOT NULL, reason TEXT NOT NULL)",
    )
    .map_err(err)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Mark projects pending and return the mark time (Unix ms). An existing
/// mark keeps its first time; the latest time and reason move forward,
/// except that a plain change never downgrades a pending `metadata` recheck.
pub fn pending_add(db: &Path, checkouts: &[String], reason: &str) -> Res<i64> {
    let at = now_ms();
    if checkouts.is_empty() {
        return Ok(at);
    }
    let mut c = open(db)?;
    pending_table(&c)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    for id in checkouts {
        tx.execute(
            "INSERT INTO pending VALUES(?1,?2,?2,?3) ON CONFLICT(checkout) DO UPDATE SET latest=max(latest,excluded.latest),reason=CASE WHEN reason='metadata' AND excluded.reason='changed' THEN reason ELSE excluded.reason END",
            params![id, at, reason],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(at)
}

/// Pending projects: id, first and latest mark (Unix ms) and latest reason.
pub fn pending_list(db: &Path) -> Res<Vec<(CheckoutId, i64, i64, String)>> {
    let c = open(db)?;
    pending_table(&c)?;
    let mut q = c
        .prepare("SELECT checkout,since,latest,reason FROM pending WHERE checkout IN (SELECT checkout FROM projects) ORDER BY since,checkout")
        .map_err(err)?;
    let rows = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(rows)
}

/// Clear marks a pass has handled. A mark whose latest change came after
/// `through` (Unix ms, taken before the pass started) stays pending.
pub fn pending_clear(db: &Path, checkouts: &[String], through: i64) -> Res<()> {
    if checkouts.is_empty() {
        return Ok(());
    }
    let mut c = open(db)?;
    pending_table(&c)?;
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    for id in checkouts {
        tx.execute(
            "DELETE FROM pending WHERE checkout=? AND latest<=?",
            params![id, through],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)
}

/// Every saved result of one kind prefix, for display without measuring.
pub fn cache_all(db: &Path, kind_prefix: &str) -> Res<Vec<(CheckoutId, String, Cached)>> {
    let c = cache(db)?;
    let mut q = c
        .prepare("SELECT checkout,kind,stamp,measured,ms,value FROM analysis WHERE substr(kind,1,length(?1))=?1")
        .map_err(err)?;
    let rows = q
        .query_map([kind_prefix], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                Cached {
                    stamp: r.get(2)?,
                    measured: r.get(3)?,
                    ms: r.get::<_, i64>(4)? as u64,
                    value: r.get(5)?,
                },
            ))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(rows)
}
