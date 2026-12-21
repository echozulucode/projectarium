# M1 interface freeze

Lead owns workspace, model, catalog service, verification, docs, lockfiles and migration integration. Specialists own only discovery/, index/ (including proposed schema.sql), desktop/ + cli/ + ui/ respectively. Shared Rust types in model/src/lib.rs use snake_case JSON, Unix seconds, opaque string IDs. Root and checkout IDs use physical volume/file identity where supported with canonical path fallback. Root preferences also pin the canonical absolute location. Different worktrees retain distinct IDs. Roots persist separately from SQLite. Folder and nested options default off. Ancestor Git ignore wins even when a descendant is explicitly selected. Never follow links. Skip catalog state. Unknown ancestry fails closed.

Discovery emits per-root candidates, counters and outcome. Poll cancellation throughout. Index stages before publishing per-root full generations, retains stale rows on unavailable, partial or canceled passes and removes only unreferenced rows on forget. Independent reader connections during scans. Errors are displayable strings. Manual force bypasses metadata reuse. Use only disposable fixtures including overlapping Unicode paths, real local Git, malicious Markdown and before/after hashes. No network or project writes during catalog use.

Frozen functions (model::* imported, cancel is &AtomicBool, progress is &Progress<'_>):
- discovery::scan(root:&Root, excluded:&[PathBuf], cancel, progress)->Batch
- index::init(db:&Path)->Res<()>, index::states(db:&Path,roots:&[Root])->Res<Vec<RootState>>, index::mark(db:&Path,event:&ScanEvent)->Res<()>, index::publish(db:&Path,root:&Root,batch:Batch,force:bool,cancel,progress)->Res<ScanEvent>, index::forget(db:&Path,id:&str)->Res<()>, index::search(db:&Path,q:&Query)->Res<Vec<ProjectSummary>>, index::detail(db:&Path,id:&str)->Res<Detail>. License filter exact enum string absent, unknown, unrecognized, conflicting, custom, or SPDX. commit range inclusive.
- catalog::Catalog::open()->Res<Self> uses PROJECTARIUM_HOME override, Clone, Send+Sync. All methods &self: roots()->Res<Vec<RootState>>, add(path:PathBuf,folders:bool,nested:bool)->Res<Root>, forget(id:&str)->Res<()>, scan(id:Option<String>,force:bool,progress:&Progress<'_>)->Res<Vec<ScanEvent>>, cancel()->(), search(q:Query)->Res<Vec<ProjectSummary>>, detail(id:&str)->Res<Detail>, folder(id:&str)->Res<PathBuf> validated, watch(self reference, progress:std::sync::Arc<Progress<'static>>)->Res<catalog::Watcher> keep alive in desktop. CLI binary projectarium, desktop binary projectarium-desktop. CLI add PATH [--folders] [--nested], roots, scan [--force] [ID], search [TEXT], detail ID, forget ID. JSON stdout.

## M2 read-only freeze

Lead owns model, discovery Git adapter, catalog, workspace manifests and lock, docs, features and verification. PA-2.1 owns activity/src and activity/tests. PA-2.2 owns preview/src and preview/tests. Desktop owns ui/main.tsx, ui/style.css, desktop/src and cli/src. Do not edit other paths. Run cargo with --locked --offline. No apply, filesystem writes, sync, repository code, package execution or arbitrary source reads in either analysis. Fixtures in temporary directories only. Use Git plumbing with NUL records. No git status/diff of worktree that could run a clean filter. No shell. No acting on untrusted path arguments. Fail closed on uncertainty. Relative item paths use slash separators. Unix seconds and snake_case JSON. DTOs in model/src/lib.rs.

- discovery::plumbing(dir:&Path,args:&[&str],input:Option<Vec<u8>>)->Res<std::process::Output> with sanitized env. Only fixed read-only Git commands. Caller checks status and stderr.
- activity::assess(c:&Candidate,months:u32,now:i64)->Res<Activity>. 1..=120 calendar months UTC, default 6. Rating dormant, low, active, review, unknown. Confidence high, limited or unknown. Staged/unstaged/untracked/ignored flags tri-state. Distinguish possible metadata drift from confirmed content changes. No Git claims for folders.
- preview::inspect(c:&Candidate,mode:PreviewMode)->Res<Inspection>. Catalog revalidates each checkout. Bare, submodule, linked worktree and folder projects return blockers. A main checkout with linked worktrees is blocked only when a worktree is registered inside it or a registration cannot be read (PA-I70). Inspect all descendants including ignored paths, protect tracked/unknown/linked/shared data, preserve exceptions, no follow. Group artifact, ignored, reference, protected. Decision review, preserve or blocked. No claims of recoverable bytes. Include provenance for ignored exclusions including global/info and negations as relevant. Return blockers for incomplete scope. No user supplied paths.
- Catalog::assess(&self,id:&str,months:u32)->Res<Activity>, Catalog::preview(&self,ids:Vec<String>,mode:PreviewMode)->Res<PreviewPlan>. Both on demand only. Lead handles physical checkout validation, fingerprints, stable immutable operation ID and expiry. UI accepts only IDs, mode, months. CLI assess ID [--months N], preview artifacts|squeaky ID [ID...]. UI show activity on demand, filter assessed results, separate batch preview modes, include/exclude projects, meaningful progress, blocked reasons/paths/bytes and expiry, no mutation controls. Use data-testid assess, preview-artifacts, preview-squeaky on action buttons. CLI JSON.

M2 snapshots cover 1–32 IDs. Duplicate IDs are collapsed in selection order. The SHA-256 ID covers serialized evidence with an empty operation_id field. Git index stamps cover NUL-delimited staged entries. The 900-second snapshot is a review copy only. No API imports a snapshot or accepts a path to act on.

## M3 safety gate and ownership

M2 read-only fixture gates passed. M3 user authorization is limited to implementation and disposable verification. PA-3.1 first, PA-3.2 apply only after PA-3.1 Windows fixture gate passes. CLI stays read-only. Windows only, same-volume local quarantine outside roots, no recursive moves, purge, shell, remote operations or automatic restore. Empty directories remain. Explicit file selections default empty. Unknown identity, metadata, Git authority or unsupported context fails closed. No reuse of M2 reports as authority.

Lead owns catalog action service, model, Git adapter, manifests, dev, docs, integration. Windows owner only catalog/src/quarantine.rs, tests inline. Policy owner only catalog/src/policy.rs, tests inline. UI owner desktop/src/main.rs and ui/main.tsx + style.css. No other edits. No commits. Cargo --locked --offline. Tests in tempfile disposable roots only.

- quarantine.rs private module uses model::Res. pub(super) fn stamp(root:&Path, relative:&str)->Res<Stamp> where Stamp: Clone+Debug+PartialEq+Eq, with pub(super) bytes:u64. pub(super) fn pin(root:&Path,relative:&str,expected:&Stamp)->Res<Pinned>. Pinned::quarantine(self,destination:&Path)->Res<()> handle-based no overwrite rename, file only to absolute new backend-generated path outside root. No source deletion fallback. Lock ancestors, check components, reparse, hardlink, streams, local NTFS same volume, change time and identity. Non-Windows reject. No caller-controlled destination over IPC.
- policy.rs private module pub(super) fn eligible(c:&Candidate, report:&ProjectPreview, mode:PreviewMode)->Res<Vec<String>>. Return exact slash-relative files only, no directories, no blocked ancestors. Validate live ownership, preserve unrecognized or unique data, reject unsupported Git states. PA-3.1 only artifacts initially. Lead verifies Git HEAD, index+HEAD tracked immunity, physical IDs, root, freshness, same-volume and full inspection equality before applying. Agent tests direct policy only.
- Catalog::cleanup_options(&self, ids:Vec<String>,mode:PreviewMode)->Res<CleanupOptions> (fresh plan from Rust, use checkout IDs in visible preview), Catalog::review_cleanup(&self,operation_id:String,selected:Vec<String>)->Res<CleanupReview> (entry IDs only), Catalog::apply_cleanup(&self,operation_id:String,confirmation:String,progress:impl Fn(usize,usize,&str))->Res<ActionReceipt>. All snake_case JSON fields defined in model. UI per-file checkboxes plus final typed confirmation, show exact full source + quarantine, size, exceptions, no disk reclaimed, progress and durable receipt incl partial failures. After apply close preview and keep receipt visible through auto refresh. No generic actions. Initially only enable Artifact action. Test selectors data-testid cleanup-options, cleanup-entry, cleanup-review, cleanup-confirm, cleanup-apply, cleanup-receipt.

After PA-3.1 verification, PA-3.2 uses the same one-shot flow with a separate mode. Version 1 records source and destination, HEAD, index fingerprint, apparent bytes, reason, exclusions and per-path results. The phrase includes mode, count and a fresh challenge. No external JSON plan is executable.

## PA-4.1
Source owner controls catalog/src/source.rs, ZIP owner catalog/src/codec.rs, desktop owner ui/main.tsx and ui/style.css. Lead owns integration including lockfile, catalog/src/archive.rs, IPC, docs and native tests. One checkout per five-minute review. Include all files by default. Any exclusions require explicit approval from a fresh artifact policy. Archive into private catalog storage, restore into a new sibling directory there. No original changes, overwrite, purge, upload, external ZIP import or M5 capability. Persist verified receipts. Recheck sources, extract and compare every member and Git evidence before publication. Test only outside user roots.

The Windows desktop invokes archive_plan with a checkout ID and archive_apply with a draft ID and the exact subset of offered omissions. Rust rejects duplicates and any additional paths. The version 1 manifest records relative slash paths, explicit directories, sizes, digests, excluded paths and an optional Git fingerprint. The receipt records ZIP SHA-256, size, local source and destination and completion time. History returns receipts, published restore paths and incomplete locations. restore_archive takes only the receipt ID. cancel_archive requests cancellation independently of scan cancellation. Published bundles are never used as cleanup authority.

## PA-4.2 · observations and read-only access
Only the isolated build copy is edited during parallel work. Windows owner controls model/src/locations.rs. Git owner controls discovery/src/git_signals.rs. Automation owner controls cli/. Lead owns integration, all other files, dependencies, tests and UI. Public signatures are frozen in model, discovery and catalog. Active roots and checkout IDs bound all enrichment. Background results are observational, invalidated on refresh, and cannot authorize any operation. No automated approvals, uploads or new write capability.

## PA-4.4 · Discovery, preferences and archive storage

Resolve the current Git boundary and commit object every time. Reuse only the timestamp of an exact verified object in the same repository within this process. A live checkout check never accepts cached worktree or remote evidence. The observation pass may reuse complete history evidence from that call. Desktop preferences set the inactivity threshold and worker count independently of root registration. The archive_location command returns a display path with no arguments and creates nothing. New verified bundles go in Archives within the catalog home. Resolve legacy and new receipts by ID and refuse ambiguous IDs.

## PA-5.1 · Recoverable removal

A Windows-only desktop review binds one independent checkout, one independently verified survivor and one complete ZIP receipt. Compare live local content and history without trusting remote availability. No network operation. Re-extract and verify the ZIP, repeat checks, require an expiring typed phrase and use an identity-bound same-volume rename without overwrite. Journal before moving. Offer recovery to the original vacant location and retain standalone ZIP restore. No purge, batch removal, CLI or MCP execution. Discovery owns catalog/src/redundancy.rs and discovery/src/lib.rs. Storage owns catalog/src/quarantine.rs. Desktop owns ui/Removal.tsx and ui/removal.css. Lead owns integration, commands, tests, and documentation.

## PA-5.2 · Windows installer and recovery continuity

Build user-level offline NSIS packages with both executables. Install only program files, keep the catalog and browser profile separate, never remove recovery data. Use two explicitly versioned builds from the current source for rehearsal. Exercise the installed desktop and CLI with isolated data, settings, Git clones and a quarantined checkout across the upgrade. Check exact hashes and recovery. No real registration, live data, remote operations, signing, publication or permanent deletion in tests.

## PA-5.3 · Release hardening

Retain the exact PA-5.2 setup as a baseline. Build 0.2.1 separately. Keep unsigned local builds distinct from production signing. Require explicit signer identity and verified timestamp before a signed release can pass. Rehearse loss of setup mid-upgrade on disposable data and recover via a new empty directory without touching partial files. Qualify clean environments separately from host testing. No publication, live installs, trust-store changes or permanent deletion.

## PA-6.1 · Review older projects and duplicate checkouts

Keep All projects as the default. Older projects requires a dated dormant assessment outside the configured window. Show the oldest evidence first. Duplicates groups two or more current matches by confirmed origin within the current root and search scope. Show changes first and distinguish file writes from commits. Allow narrowing to older members after grouping. Selecting a group takes a snapshot of its visible members. Never infer a keeper, approval or safe deletion. Keep existing individual archive, cleanup and checkout confirmations. Signing on hold.

## PA-6.2 · Keepers, older evidence and space receipts

Persist one preferred checkout per supported origin in private catalog storage. Accept checkout IDs only. Never write a marker in a project. A designated keeper cannot be retired. A conflicting survivor requires a separate designation change. No automatic removal or approval. Include dated older review candidates outside the configured calendar window with clear evidence labels. Folder date is a last-resort estimate, never human activity. Report logical bytes and drive free-space changes separately. No purge or signing. All execution tests use synthetic disposable catalogs.

## PA-6.3 · Individual folder projects

Root.single defaults to false for existing catalogs. Catalog::add_project(PathBuf) returns a Root with single=true, folders=false and nested=false. The native add_project picker returns that Root or null. Persist the existing filesystem identity. Publish exactly one Folder candidate with that ID, even without markers. No recursive discovery through that entry. Refuse Git boundaries, protected or generated locations, links and replacement identities. Never silently convert a recursive root or broaden a single project. Overlaps share a candidate. Forget removes only that membership. Existing archive checks apply, cleanup and retirement remain unavailable for folders. No project writes or permanent deletion.

## PA-6.4 · Relink and simplify cleanup

Relink only an individual project to the same verified filesystem identity. The Rust picker returns a short-lived review {token,id,previous,path}. Confirm by token only, recheck both configuration and folder, refresh and persist without source writes. Reject copies, replacements, Git, links and excluded locations. No implicit relocation through Add project.

Group approved top-level node_modules, venv or .venv as a single quarantine entry only when all contents pass strict ownership and safety checks. Protect unknown work. Require confirmation and fresh evidence. See PA-6.7 for current selection defaults. Keep ordinary cleanup distinct from Squeaky Clean. Explain missing commits and surface warnings ahead of optional detail. Permanent deletion remains disabled.

## PA-6.5 · Folder review contract

One checkout-relative folder per choice. Each manager must account for every member through the shared pinned layout. Never accept a new path at apply. Collapse child diagnostics to folder totals and surface the first actionable blocker. Ordinary build cleanup and ignored-folder review stay separate. Keep irreversible deletion disabled.

Folder navigation uses the clicked project or configured location ID. Copy the displayed saved path. Recheck freshness, exclusions and physical identity in Rust before launching Explorer. The menu accepts no paths or commands from the renderer and cannot start cleanup.

## PA-6.6 · Routine build cleanup

Manager owners extend only their Windows verifier and tests. Keep the pinned inventory, digest comparison, selection, confirmation and quarantine interfaces. The lead owns Git checks, UI, verification and documentation. No commit or push is requested for routine output. Preserve unknown work and show actionable exceptions.

## PA-6.7 · Recommended cleanup

Manager owners extend only their own verifier and tests. Lead owns interfaces, confirmation, UI and docs. Preselect verified ordinary artifacts. A warning-free ordinary plan may use one explicit quarantine confirmation bound to its immutable selected IDs. Keep typed review for exceptions and Squeaky Clean. Keep all revalidation and receipts.

## PA-7.2 · Output sizes and storage impact

The desktop requests a size pass and supplies only checkout IDs and the pass number. Each check revalidates catalog membership, uses the bounded inspection walk and counts apparent file lengths once per path under recognized Cargo, npm or Python environment folders. Supported checkouts use local manifest or environment markers. These figures include protected files and may count multiple names for hard-linked content. Unavailable, unsupported, ambiguous and incomplete measurements remain unknown. No draft is generated by this pass. Canceling the pass is independent of catalog refresh and archive cancellation.

Only the Rust draft supplies source, destination and move evidence. A process-local hash of the verified entry evidence helps label changes between drafts. It confers no authority. Retry uses fresh IDs, keeps previously declined choices off, leaves new paths unchecked and never carries approval. Explorer navigation uses the current operation and checkout IDs to resolve the first tracked blocker’s parent. Revalidate the registered parent identity and location before navigation. Do not accept paths from the renderer.

## PA-7.3 · Selection continuity

A selection records project intent by checkout identity and exact path within the current view. On refresh, retain only matching, visible, non-stale projects. Drop a departed selection permanently even if the project returns. Never extend a selection to a new match. Previous results may hold a place during a labeled recheck. The inspector and coverage use fresh observations only. Refresh always invalidates the prior cleanup approval.

Snapshot the review order when opening batch cleanup. Each continuation takes at most 32 as-yet unreviewed members still in scope. Remove a project from the selection only when every offered entry has a matching deletion or quarantine success in the receipt. Declined, failed and skipped choices cannot silently enter the next group. Request a new Rust draft, explicit confirmation and live revalidation for each group. No restored approval or expanded action interface.

## PA-7.4 | Retry and history

Queue results live until dismissed. Only failure offers a new review for the original checkout ID and path. Never reuse a draft, omissions or confirmation. History reads published archive receipts and completed cleanup ledgers in catalog storage. Only confirmed moves appear. Search uses receipt paths, independent of the live catalog. Opening accepts IDs and comparison evidence, derives the location in Rust and checks it again. No restore, execution or permanent deletion through navigation. Exercise mixed results, restarts and replacement with disposable Windows projects.

## PA-7.5 | Permanent build cleanup

Only the desktop can explicitly approve permanent deletion of specific verified generated output from an immutable ordinary cleanup plan. Recheck Git, paths, protection, identities and contents. Delete by handle, bottom up, without a recursive path delete or retry on new content. Stop on failure and report partial results. Leave project roots, archives, checkout recovery, scratch quarantine, CLI and MCP outside this capability. Distinguish logical bytes removed from measured drive change. Use only disposable NTFS fixtures.

## PA-8.1 · Cleanup without typed codes

Owner decision, 2026-12-19: no typed confirmation codes. This amends PA-6.7, PA-7.3 and PA-7.5 for Clean and Deep clean (formerly Squeaky Clean). Only selected entries decide how cleanup is confirmed. Verified build output is one button. Selected entries that are not verified output (Deep clean's ignored files) are confirmed together, by name: `confirm_cleanup` must receive exactly those entry IDs as `risky`, or nothing runs. Warnings, exclusions and blocked projects are shown under Not cleaned and never escalate the confirmation.

One draft covers up to 1,000 checkouts, inspected internally in snapshots of 32. A draft is used as-is for 300 seconds. After that, confirming rebuilds it for the selected projects and carries the selection by checkout, path and evidence hint. Any difference returns `CHANGED` and touches nothing; the dialog inspects again and marks the change. Every selected item is still revalidated before the run and again before it is touched. A failure stops only the rest of the same project; other projects continue. Permanent cleanups appear in Cleanup history as records without a location to open. Clean deletes only verified generated output. The older phrase-based engine calls remain for compatibility but the desktop no longer uses them.

### Deep clean scope (owner decision, 2026-12-19, second round)

Deep clean works without a first commit; tracked and staged files still come from the index, and damaged or unborn-but-dirty Git metadata still fails closed. It offers Clean's build output plus every untracked item that the project's own `.gitignore` files match, at any depth and under any name. Ignored folders are offered whole when every member qualifies, and otherwise file by file. All of it starts selected and is deleted permanently through `confirm_cleanup` with the same handle-bound, bottom-up deletion and revalidation as Clean. Nothing moves to quarantine. Still never touched: tracked or staged files, personal and `info/exclude` rules, negated rules, nested repositories, links and hard links, `.projectarium-keep`, shared and system locations, and private-looking names (`.env*`, `id_rsa*`, `id_ed25519*`, `*.pem`, `*.key`, `*.pfx`, `*.p12`, `secrets`, `credentials`, `keys`, `.ssh`). The review shows totals only; the item list and its checkboxes are under Details. There is no second confirmation step. The Recycle Bin option remains PA-8.4.

### One review with two scopes (owner request, 2026-12-19)

The cleanup dialog opens as soon as it is asked for and shows progress until its scope is inspected. Clean and Deep clean are a toggle at the top of the same dialog; each shows its default total once known. After the first scope, the desktop inspects the other scope in the background, one inspection at a time. The engine keeps the other scope's draft for the same checkouts as a standby, so either can be confirmed; a review for other checkouts drops the standby. Confirming waits for any running inspection. Nothing about selection, revalidation or deletion changes. The main view is a headline total, one sentence and one button. The item list, Not cleaned reasons, tracked-file notes and evidence share one Details section. A cleanup with no problems closes the dialog and shows a dismissible notice with the reclaimed space. A cleanup with problems keeps the dialog open with the result.

## PA-8.4 · Recycle Bin for Deep clean (owner approved, 2026-12-19)

Deep clean sends what only `.gitignore` names (entries that are not verified build output) to the Windows Recycle Bin through `IFileOperation` with `FOFX_RECYCLEONDELETE`, silent and without confirmation, on a dedicated COM apartment thread. Verified build output, in either scope, is still deleted permanently. Each item is revalidated immediately before the call (file pin or folder snapshot, local rule, Git state, keep marker, protected locations). The shell call is path based, so a short window remains between that check and the move. A progress sink refuses the delete when Windows signals it would not recycle (no `TSF_DELETE_RECYCLE_IF_POSSIBLE`), so a too-large item, a disabled bin or an unsupported drive leaves the item in place and reports it as not cleaned. If Windows still deletes without a Recycle Bin item, the receipt says so. Receipt status `recycled` with zero reclaimed bytes; history shows "In the Recycle Bin". No new quarantine is created by the desktop. Not yet done from the PA-8.4 plan: Restore and Release for legacy quarantine in history, v2 receipts with a `disposition` field, and the volume fixtures (small bin quota, FAT32 VHD, junction, 100k files, upgrade from 0.2.1). Rust tests use a simulated bin (`simulate_recycle_bin`); one ignored test exercises the real bin.

## Indexing · fast list, saved checks, per-project freshness (2026-12-19)

Full process and metrics: [indexing](indexing.md).

- `discovery::scan_streaming(root, excluded, cancel, progress, found)` hands each folder with a Git marker to one of 8 workers and calls `found` with each finished repository's projects. `discovery::scan` is the same with no callback. Project order in a `Batch` is by path.
- `index::Publisher` (`begin`, `add`, `finish`) publishes in short transactions while discovery runs. Membership is added as projects are confirmed and pruned only by a complete pass. `index::publish` is unchanged for whole batches.
- `ScanEvent.started` (Unix seconds) and new `Counters` fields (`projects`, `repositories`, `folders`, `jobs`, `workers`, `first_ms`, `git_ms`, `publish_ms`, `total_ms`) are serde-defaulted, so older saved events still load.
- Freshness: `ProjectSummary.stale` is true when the root is unavailable or never confirmed, or the project's `checked` time is before the start of the root's latest finished pass (complete, partial or canceled). A `scanning` event keeps the previous state. Seconds resolution: a project confirmed in the same second a pass starts counts as confirmed.
- Saved analysis: table `analysis(checkout, kind, stamp, measured, ms, value)`, created on first use without changing `user_version`, so an older build still opens the catalog. Kinds `observe:<months>` and `output`. Reuse rules and the stamp are in [indexing](indexing.md#3-and-4-saved-checks-and-sizes). `Observation.protected` is always computed fresh. Cleanup forgets saved results for the projects it touched.
- Commands: `observe` and `output_bytes` take optional `force`; new `reindex { project?, root? }` and `index_metrics`. Event `analysis-changed` carries checkout IDs the watcher saw change. CLI: `projectarium index [--force] [ROOT_ID]`.
- `Catalog::refresh_project(id)` rechecks one Git project and its subtree (folder projects: the folder only) without pruning; the next full pass reconciles removals. `Catalog::watch_with(progress, changed)` routes events as described in [indexing](indexing.md#watcher).
- New roots from the desktop picker use `folders` and `nested` on. Cleanup review no longer treats `*.zip` as data-like; a ZIP named by `.gitignore` is an ordinary ignored file.

## Python environments are one unit (owner request, 2026-12-19)

- Recognized by marker, not name: a folder below the project root holding a regular `pyvenv.cfg` (venv, virtualenv, uv) or a `conda-meta` folder with a regular `history` file (conda). A folder named `env` or `venv` without a marker is ordinary content.
- `preview::walk` records it as `Entry::Environment(bytes)` from a metadata-only walk and lists nothing inside; a link, junction or unreadable folder inside makes it `Block`. `inspect_tree` reports one item, group `environment`, decision `review`, in both Clean and Deep clean, at any depth, with or without a `.gitignore` rule. It is blocked when the folder or anything inside it is tracked, its parent is a protected location, or the matching rule is negated or external.
- Engine: `directory_choice` accepts `environment` items without a rule; it checks the keep marker, tracked paths, configured roots inside it, and `trees::inspect_environment` (protected and shared locations, then a summary of file count, bytes and newest modification time; no file is opened). Environments are `recommended`, so Deep clean deletes them permanently like other build output rather than recycling.
- Delete: `trees::delete_environment` re-summarizes and compares, opens every member for deletion first (a running interpreter or a locked file stops it before anything is removed), then deletes deepest first by handle. Links fail closed. A file with other hard links (conda's package cache) loses only this name.
- Late changes still stop the batch: any change to the project's review, such as a new file or a replaced member, blocks the item, as for other build output.

## Startup catch-up, listing-only sizes, secrets and locks (2026-12-19)

- `Catalog::catch_up(progress) -> CatchUp { rescanned, changed, unchanged, ms }`; desktop command `catch_up`, CLI `projectarium catch-up`. The UI calls it at startup instead of `scan`.
- `Batch.walked` (serde default) lists folders outside repositories with their modified time (ms); a complete pass saves them in table `walked(root, path, mtime)`, created on first use. `discovery::modified_ms`.
- Analysis stamp adds one level inside top-level `target`/`node_modules` and `preview::source_summary` (count, bytes, newest time; listing only). `analyzed` takes a `timeless` predicate; time expiry is gone except for observations with activity inside the window (24 h). `index::cache_stamps`.
- `preview::output_bytes` is listing-only (`walk::output_bytes`), includes Python environments and Unity `Library/PackageCache` (`preview::unity_package_cache`, `preview::disposable`); a repository inside a build folder is counted.
- Every index connection has a 15 s busy timeout. Cleanup review and execution take `actions.lock` (waits up to 120 s) instead of the index writer lock.
- `ArchivePlan.secrets`; `catalog::archive::secret(path)`. Secrets are always omitted and recorded in `ArchiveReceipt.excluded`; restore verification skips the Git status summary only when secrets were omitted. Removal refuses an archive that omitted secrets.

- Write transactions in `index` begin immediate. `index::rules` / `index::set_rules` record a rules version per root; `catalog::RULES` (2). A complete scan records it; `catch_up` rescans roots below it and reports them in `CatchUp.outdated`.
- `index::metadata::recognize(text)` labels standard license wordings; multiple `LICENSE-*` files with different recognized licenses read "A OR B". License stamps start with `t2:`.
- Discovery skips Unity `Library` (beside `ProjectSettings/ProjectVersion.txt`), `PackageCache` and Python/conda environments.
- UI `useOutputSizes` keeps one queue per epoch and exposes `measuring` (ids in flight).

- `Counters.skipped`: folders left out as linked, unreadable or with a broken Git pointer. Subtree errors no longer make a pass partial.
- `Catalog::remove_missing_below(path)`, `index::remove_projects`, `index::touch_walked`. The watcher drops projects that vanished instead of rescanning, and rate-limits its rescans (3 minutes, `PROJECTARIUM_RESCAN_GAP_MS`).
- `preview::next_build(dir)`; `.next` joins `preview::disposable`.

## PA-8.8 saved cleanup reviews

Desktop cleanup_options accepts an optional refresh flag and returns the number of reused projects alongside options and snapshot. The warm_cleanup command accepts one checkout ID and a mode and never publishes a draft. Each interactive request receives fresh IDs. Check again bypasses inventory. Only confirm_cleanup can translate a disk-only selection into a rebuilt live choice. Existing action revalidation and the separation between Clean, Deep clean and archive remain in force. See [inventory lifecycle](indexing.md#cleanup-inventory).

## PA-8.9 · Saved estimates and completed folders

Clean may show a saved estimate of any age when the checkout and change stamp match under active monitoring. Deep clean retains journal checks for restart reuse. Check again forces fresh inspection. Stored estimates never authorize deletion. Fresh matching preserves reviewed item IDs in receipts, including a mixed selection rebuilt during confirmation.

A selected recommended generated directory verified missing under the same accessible, pinned parent chain earns `already_absent` with zero bytes and no destination. The desktop counts this as complete. It is excluded from deletion history. Ordinary ignored files, missing parents and replacement links cannot qualify. Changed remaining choices still require review.

The whole-folder policy in [the rules](indexing-rules.md) includes untracked private-looking members of recognized package and build caches. Outside these units, database names and their WAL, shared memory and rollback companions stay protected. Update the inventory policy fingerprint whenever eligibility changes.

## Archive section (shelf)

Read-only browsing of ZIP files under `Archives` in the catalog home, plus legacy `archive-*/project.zip` bundles. Commands `shelf`, `shelf_files`, `shelf_search`, `shelf_preview` take an archive ID that must match a ZIP found by walking the folder again (path below the home, never a caller path). The walk skips links, `packing-`, `verifying-` and `restoring-` staging folders and each bundle's `private` folder (counted as "private files kept beside the ZIP", never listed or opened), and lists online-only cloud files without opening them. `shelf_extract` writes one entry to a path the owner picks in the native save dialog, through a temporary file beside it. `open_shelf_folder` without an ID creates `Archives` if missing so ZIPs can be dropped in. File lists are cached as one JSON per ZIP in `ArchiveIndex` (keyed by path, size and modified time); a list whose ZIP is gone is deleted at the next listing. Nothing here deletes or modifies a ZIP.
