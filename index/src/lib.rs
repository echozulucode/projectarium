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
fn open(path: &Path) -> Res<Connection> {
    let db = Connection::open(path).map_err(err)?;
    db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
    Ok(db)
}
fn reader(db: &Path) -> Res<Connection> {
    Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)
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
    let tx = c.transaction().map_err(err)?;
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
    c.execute(
        "INSERT INTO scans VALUES (?1,?2,?3,?3)
      ON CONFLICT(root) DO UPDATE SET event=?2,fresh=?3,generation=generation+?3",
        params![
            event.root,
            serde_json::to_string(event).map_err(err)?,
            complete
        ],
    )
    .map_err(err)?;
    Ok(())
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
    let tx = c.transaction().map_err(err)?;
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
    let mut c = open(db)?;
    let tx = c.transaction().map_err(err)?;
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
    EXISTS(SELECT 1 FROM membership m JOIN scans USING(root) WHERE m.checkout=p.checkout AND fresh=0)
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
    let tx = c.transaction().map_err(err)?;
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
