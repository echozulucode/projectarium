mod mcp;
use catalog::Catalog;
use model::*;
use std::collections::VecDeque;

const HELP: &str = "projectarium commands (JSON output)
  add PATH [--folders] [--nested]    configure or update a root
  add-project PATH                   include one non-Git folder without discovering children
  roots                              show root IDs and scan status
  scan [--force] [ROOT_ID]           update the catalog
  index [--force] [ROOT_ID]          measure hints and build output sizes, print timings
  catch-up                           update only what changed since the last run, print it
  search [TEXT] [--root ID] [--license VALUE] [--since UNIX] [--until UNIX]
  detail CHECKOUT_ID                 read indexed metadata and README
  assess CHECKOUT_ID [--months N]    assess local activity over 1–120 months (default 6)
  preview artifacts|squeaky CHECKOUT_ID [CHECKOUT_ID...]  read-only inspection
  observations [ROOT_ID]             six-month signals and opaque origin groups
  archive-summary CHECKOUT_ID        archive inclusion counts only
  archives                           list saved archive receipts
  verify-archive ARCHIVE_ID          check ZIP SHA-256 against saved receipt
  mcp --root ROOT_ID [--root ID...]  serve scoped local read-only tools over stdio
  forget ROOT_ID                     remove from catalog only
  --version                          print the version

Dates are inclusive local HEAD commit timestamps in Unix seconds.
No command changes a project.";

fn json(value: impl serde::Serialize) -> Res<String> {
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

fn run(mut args: VecDeque<String>) -> Res<String> {
    let command = args.pop_front().unwrap_or_default();
    if matches!(command.as_str(), "" | "--help" | "-h" | "help") {
        return Ok(HELP.into());
    }
    if matches!(command.as_str(), "--version" | "-V" | "version") {
        return Ok(concat!("projectarium ", env!("CARGO_PKG_VERSION")).into());
    }
    if command == "mcp" {
        mcp::serve(args)?;
        return Ok(String::new());
    }
    let cat = match command.as_str() {
        "observations" | "archive-summary" | "archives" | "verify-archive" => {
            Catalog::open_existing()?
        }
        "roots" | "detail" | "assess" | "preview" | "forget" | "add" | "add-project" | "scan"
        | "search" | "index" | "catch-up" => Catalog::open()?,
        _ => return Err(HELP.into()),
    };
    let usage = || HELP.to_string();
    match command.as_str() {
        "observations" if args.len() <= 1 => {
            let root = args.pop_front();
            if let Some(id) = &root {
                if !cat.roots()?.iter().any(|s| s.root.id == *id) {
                    return Err("Unknown root".into());
                }
            }
            let rows = cat.search(Query {
                root,
                ..Default::default()
            })?;
            let mut observations = Vec::with_capacity(rows.len());
            for p in rows {
                let id = p.candidate.id;
                let data = match cat.observe(&id, 6) {
                    Ok(report) => serde_json::to_value(report).map_err(|e| e.to_string())?,
                    Err(_) => serde_json::json!({"id":id,"unavailable":true}),
                };
                observations.push(data)
            }
            json(observations)
        }
        "archive-summary" if args.len() == 1 => json(cat.archive_summary(&args[0])?),
        "archives" if args.is_empty() => json(cat.archives()?),
        "verify-archive" if args.len() == 1 => {
            json(serde_json::json!({"id":args[0],"sha256_matches":cat.verify_archive(&args[0])?}))
        }
        "roots" if args.is_empty() => json(cat.roots()?),
        "detail" if args.len() == 1 => json(cat.detail(&args[0])?),
        "assess" => {
            let id = args.pop_front().ok_or_else(usage)?;
            let months = match args.len() {
                0 => 6,
                2 if args[0] == "--months" => args[1].parse::<u32>().map_err(|_| usage())?,
                _ => return Err(usage()),
            };
            json(cat.assess(&id, months)?)
        }
        "preview" if args.len() >= 2 => {
            let mode = match args.pop_front().as_deref() {
                Some("artifacts") => PreviewMode::Artifacts,
                Some("squeaky") => PreviewMode::Squeaky,
                _ => return Err(usage()),
            };
            json(cat.preview(args.into(), mode)?)
        }
        "forget" if args.len() == 1 => json(cat.forget(&args[0])?),
        "add-project" if args.len() == 1 && !args[0].starts_with("--") => {
            json(cat.add_project(args[0].clone().into())?)
        }
        "add" => {
            let path = args.pop_front().ok_or_else(usage)?;
            if path.starts_with("--") || args.iter().any(|a| a != "--folders" && a != "--nested") {
                return Err(usage());
            }
            json(cat.add(
                path.into(),
                args.contains(&"--folders".into()),
                args.contains(&"--nested".into()),
            )?)
        }
        "scan" => {
            let force = args.contains(&"--force".into());
            args.retain(|a| a != "--force");
            if args.len() > 1 {
                return Err(usage());
            }
            json(cat.scan(args.pop_front(), force, &|_| {})?)
        }
        "catch-up" if args.is_empty() => {
            let report = cat.catch_up(&|_| {})?;
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
        }
        "index" => {
            let force = args.contains(&"--force".into());
            args.retain(|a| a != "--force");
            if args.len() > 1 {
                return Err(usage());
            }
            let root = args.pop_front();
            if force {
                if let Some(id) = &root {
                    cat.reindex(None, Some(id))?;
                } else {
                    for state in cat.roots()? {
                        cat.reindex(None, Some(&state.root.id))?;
                    }
                }
            }
            let rows = cat.search(Query {
                root,
                ..Default::default()
            })?;
            let ids: Vec<_> = rows
                .into_iter()
                .filter(|r| !r.stale)
                .map(|r| {
                    (
                        r.candidate.id,
                        matches!(r.candidate.kind, DiscoveryKind::Git | DiscoveryKind::Nested),
                    )
                })
                .collect();
            let next = std::sync::atomic::AtomicUsize::new(0);
            let failed = std::sync::atomic::AtomicUsize::new(0);
            let measure = |sizes: bool, pass: &(dyn Fn(&str) -> Res<()> + Sync)| {
                let clock = std::time::Instant::now();
                next.store(0, std::sync::atomic::Ordering::Relaxed);
                std::thread::scope(|s| {
                    for _ in 0..4 {
                        s.spawn(|| loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some((id, has_output)) = ids.get(i) else {
                                break;
                            };
                            if sizes && !has_output {
                                continue;
                            }
                            if pass(id).is_err() {
                                failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                        });
                    }
                });
                clock.elapsed().as_millis() as u64
            };
            let observe_ms = measure(false, &|id| cat.observe(id, 6).map(|_| ()));
            let sizes_ms = measure(true, &|id| cat.output_bytes(id, || false).map(|_| ()));
            json(serde_json::json!({
                "projects": ids.len(),
                "size_skipped":ids.iter().filter(|(_,can_size)|!*can_size).count(),
                "failed": failed.into_inner(),
                "observe_ms": observe_ms,
                "sizes_ms": sizes_ms,
                "metrics": cat.analysis_metrics()?,
            }))
        }
        "search" => {
            let mut query = Query::default();
            while let Some(a) = args.pop_front() {
                let mut next = || args.pop_front().ok_or_else(usage);
                match a.as_str() {
                    "--root" => query.root = Some(next()?),
                    "--license" => query.license = Some(next()?),
                    "--since" => query.since = Some(next()?.parse().map_err(|_| usage())?),
                    "--until" => query.until = Some(next()?.parse().map_err(|_| usage())?),
                    _ if !a.starts_with("--") && query.text.is_empty() => query.text = a,
                    _ => return Err(usage()),
                }
            }
            json(cat.search(query)?)
        }
        _ => Err(usage()),
    }
}

fn main() {
    match run(std::env::args().skip(1).collect()) {
        Ok(s) if s.is_empty() => (),
        Ok(s) => println!("{s}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }
}
