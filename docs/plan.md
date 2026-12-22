---
type: plan
---
# Projectarium: find, reclaim, and archive development projects

**0.3.1 release gate (PA-I76).** v0.3.0 shipped after same-revision CI and release runs passed. Before tagging v0.3.1, review the refreshed README and qualify the standard Tauri NSIS migration against the actual published v0.3.0 installer, including a custom path, signed in-app update, catalog and archive preservation, and fail-closed handling of incompatible destinations. Neither a fresh install nor the older historical fixture closes that gate. Use separate fresh-install and legacy-upgrade destinations, and verify uninstall removes the fixture program files before changing phases. Hosted dry run 50967670503 failed at the legacy baseline installation; 51069800982 passed actual installation and upgrade but failed at the desktop binary equality check. Use the documented Tauri NSIS marker-adjusted reference hash, keep the CLI comparison exact, and rerun before tagging. After the one-time legacy migration is qualified, retain the rehearsal as a targeted installer-change qualification rather than requiring the old v0.3.0 migration indefinitely.

**Status:** M1–M5, PA-6.1 through PA-6.7, PA-7.1 through PA-7.5 and PA-8.1 through PA-8.9 are integrated on Windows. PA-8.1 follows the [UI/UX review](reviews/ui-ux/README.md): cleanup has no typed codes, one review for any selection size, and Deep clean (formerly Squeaky Clean) as the deeper scope. The last installer rehearsal predates the new views. Archiving preserves the original. Checkout quarantine requires a separate review. See [contract](contract.md) and [verification](status.md).
**Main objective** (owner, 2026-12-19): reclaim space. Clean offers whole regenerable folders, including pnpm `node_modules` and Next.js build folders with links, in one review; caution protects user work, not generated folders. See [AGENTS.md](../AGENTS.md) and the [review hand-off](handoff.md).
**Next step** is PA-8.10. Measure why background checks restart and how much work an unchanged checkout triggers. Queue changes for the next scan, update remaining cleanup estimates from receipts and stabilize both panes. Track confirmation overhead separately under PA-I58. See the [new session prompt](handoff.md). Signing remains on hold and permanent project deletion stays disabled.

## Productivity priorities

PA-7.1 through PA-7.5 are integrated. See the per-package evidence in [status](status.md) for tested paths and measurement gaps. Existing scenarios remain regression requirements. Record the starting and final number of actions, repeated decisions and time to complete each task on the same disposable Windows catalog. Include keyboard use, background refresh and cancellation. A scenario passes only after observing the result in the app.

| Order | User task and current gap | Desktop acceptance gate |
| --- | --- | --- |
| [PA-7.1](status.md#pa-71-find-the-right-copy) | [Find the right copy](../features/observations.feature). Counts alone leave the user searching again. | One action from a notice shows all five copies, the one edited copy first, keeper, paths and dates together. Start review from that comparison. Explain unique work beside a blocked removal. From [empty search](../features/search.feature), drop just the restrictive filter. From a [completed empty scan](../features/add-root.feature), offer Add project at that root. Never treat an offline root as empty. |
| [PA-7.2](status.md#pa-72-output-sizes-and-storage-impact) | [Decide whether cleanup is worthwhile](../features/keeper_review.feature) before approving a move or archive. | Measure build output in the background for every Git checkout (on-demand until the [indexing](indexing.md) change). Rank measured build output with unknown sizes last. Keep browsing responsive and avoid full-tree startup scans. Before approval show destination, same-drive quarantine savings of zero and extra storage for a ZIP that leaves the source intact. Never infer authorization from a size estimate. |
| [PA-7.3](status.md#pa-73-selection-continuity) | [Finish a selection](../features/large-catalog.feature) across refresh and cleanup groups. | Select 35 once, review 32 then 3 with separate confirmations. Retain position, filters and unchanged visible selections across refresh. Explain dropped selections and exclude newcomers. [Retry one root](../features/refresh.feature) without rescanning the others. Preserve intent only. Invalidate stale approvals and revalidate every move. |
| [PA-7.4](status.md#pa-74-retry-and-history) | [Resume interrupted work](../features/archive.feature). Users need to find the unfinished task and the successful results. | For one successful, one skipped and one failed archive, offer fresh review only for the failure. Identify verified copies by source path and date after restart. Locate [quarantined output](../features/quarantine.feature) by project with original and current paths. Validate identity before opening a location. |
| [PA-7.5](status.md#pa-75-permanent-build-cleanup) | [Reclaim space from verified output](../features/routine_build_cleanup.feature) | Confirm permanent deletion of specific generated items. Revalidate and delete only reviewed objects. Distinguish logical bytes, estimated allocation released and observed drive change. Preserve projects, unknown files and existing quarantine. |
| [PA-8.1](status.md#pa-81-cleanup-without-typed-codes) | [Clean many projects at once](../features/clean_many_projects.feature). Typed codes and 32-project groups made routine cleanup slow. | One review and one confirmation for any selection. Typed codes removed; Deep clean items confirmed as one named batch. Unselected warnings never escalate. Expired reviews rebuild silently; changes are marked and nothing runs. One project's failure leaves the others cleaned. Permanent cleanups listed in history. See [plan](reviews/ui-ux/07-work-package-pa-8.1.md). |
| [PA-8.4 first slice](status.md#pa-84-recycle-bin-for-deep-clean-first-slice) | Deep clean can be undone. | What only `.gitignore` names goes to the Recycle Bin; verified build output is deleted. Restore and Release for legacy quarantine, v2 receipts and volume fixtures remain. |
| [Indexing follow-ups](status.md#startup-changes-only-faster-sizes-clean-during-indexing-2026-12-19) | Owner feedback rounds of 2026-12-19: slow startup, database locked, stalled progress, licenses, generated folders as projects, secrets in archives. | Startup updates only what changed; sizes from listings; Clean during indexing; MIT and Apache texts recognized; Unity Library, PackageCache, Python environments and `.next` are never projects and are cleaned whole; broken checkouts skipped without a warning; watcher rescans at most every 3 minutes; archives leave out secrets. |
| [Tool folders, submodules, Clean and restart](status.md#tool-folders-submodules-right-click-clean-faster-review-and-restart-2026-12-19) (PA-I38 to PA-I42) | Tool folders such as `.agents` and `.devenv` listed as projects; Qt submodules listed; right-click Clean names the wrong project; Clean slow although indexed; restart looks like a full re-index. | Done: dot folders and folders inside folder projects are not projects; submodules hidden unless asked for; right-click Clean selects and names the right project; review about twice as fast, still revalidated before deletion; one listing per project per session while the watcher runs. Next: measure a restart on the owner's roots; batch the Git activity commands (PA-I32). |
| [pnpm and Next.js reviews, indexing rules](indexing-rules.md) (PA-I43 to PA-I45) | Deep clean on a pnpm and Next.js 16 project ran over a minute and offered nothing; then offered only 7.6 MB because `node_modules` was set aside. | Done: `node_modules` (npm, Yarn, pnpm), Cargo `target` and `.next`/`.next-*` are whole units in Clean and Deep clean; links inside are removed as links, never followed; skill folders and folders below folder projects are not projects (rules 4). Next: the [review round](handoff.md). |
| [Indexing](status.md#fast-first-list-and-background-indexing-2026-12-19) (PA-8.2 sizing, part of PA-8.9) | [Index a large root](../features/indexing.feature). The first list was slow, every project showed stale and sizes needed a button. | Projects appear as found, checks and sizes fill in automatically and are reused until a project changes, Reindex for a location or a project, per-project freshness, metrics for every pass. Process in [indexing](indexing.md). |

Keep [ordinary cleanup](../features/recommended_cleanup.feature) short throughout PA-7.2. A clean review needs one explicit confirmation, with evidence and receipts optional to read. Explain any exception next to the affected folder and offer a safe next step. Recheck in place, retain explicit opt-outs and require fresh confirmation. Keep uncertain content protected, Squeaky Clean separate and every archive individually approved. Do not add a purge or relax any recovery gate. Further package layouts still require independent fixture evidence.

### Review examples by priority

| Problem | Previous step | Revised step |
| --- | --- | --- |
| Implementation detail hides flicker | “Then the panel stays mounted at the same width” | “Then the details stay visible without a blank flash or shifting the results” |
| The previous rule excluded old drafts | “Then only dated dormant projects beyond the configured threshold appear” | “Then only the three-year-old and seven-month-old projects appear” |
| A routine review implies picking files again | “Then I can check the scope before choosing any files” | “Then I see which projects are in scope with only verified output checked” |
| Technical wording hides the decision | “When the developer requests an artifact preview” | “When the developer reviews ordinary cleanup” |

## 1. Core user tasks

| Intent | First useful UI | Evidence shown |
| --- | --- | --- |
| Find a project I remember | Library sidebar, search cards, Markdown detail, Open Folder | Folder/README title, README match snippet, source root, dates with source labels, license evidence |
| Tidy build output | Filter older projects and review preselected verified folders | What will be deleted, what stays and estimated disk impact |
| Archive old work | Queue selected projects and review what each archive will contain | Local activity evidence, Git state, ZIP contents/verification and original-folder status |
| Drop a clone I used for a bug fix | Separate “possible redundant checkout” filter and evidence view | Local work, surviving checkout, verified archive and blockers |

Borrow Assetarium/Iconarium’s browsing interaction, not asset-rendering machinery: narrow sidebar (roots and saved filters), compact results with snippets, README detail, an optional Older filter and coverage counts, and an Operations review panel. Use React/TypeScript/Vite with Tauri 2, a portable Rust core and CLI, and bundled SQLite/FTS5. Exact toolchain and frontend libraries are implementation decisions. The CLI is useful for fixture tests and read-only automation, not unattended deletion. Use the local read-only MCP interface alongside the CLI. Defer services, global cache cleanup and cloud sync.

## 2. Discovery and indexing

**Individual projects.** An explicit non-Git folder has its own catalog membership, even without project markers. Discover only the selected folder. Keep a parent scan root independent and deduplicate the results. Include artwork and document timestamps in bounded activity checks. Only the ordinary project metadata and root README enter search. See [individual folder usage](../README.md#use-it).

**Explicit roots.** Persist opt-in base directories; reject drive/filesystem roots by default. Normalize paths, deduplicate overlaps without assuming every filesystem is case insensitive, and use physical identity where supported. Tag which roots include a checkout. Never follow directory symlinks or Windows junctions/reparse points during discovery. Handle unreadable/offline roots as unavailable, not empty; successful scans can reconcile stale entries, canceled or partial scans cannot. Preserve the last good catalog as stale. Always exclude Projectarium's cache, configured archive destination and scratch/quarantine staging.

**Project boundaries.** A validated root with a .git directory or .git pointer file is the primary anchor. Verify top-level/worktree identity, record submodules, linked worktrees and bare repos separately, and group shared Git metadata without conflating distinct checkouts. Avoid walking whole artifact trees. After a Git boundary, prune ignored subtrees before checking for child candidates; use repository ignore semantics and a bounded child-repository pass, not a full content scan. Default to one card for a repo, not one for each subproject README; non-ignored independent nested repos can be separate cards (explicit opt-in in MVP); registered submodules are relationship entries, not ordinary removable clones. If the same nested folder is selected as a second base, an ignored parent boundary still suppresses it unless the owner separately changes the policy. An ignored reference clone never appears in normal results. If Git/ignore evidence is unavailable, fail closed for nested discovery rather than promoting unknown children.

**Optional README-only mode.** Look for a root README.md (case variants according to filesystem), only outside known Git project boundaries and configured skips. Label it “folder project”; show why it was classified and support per-root opt-in and override. Avoid trying to catalog every README under build, documentation, vendor or fixture trees. No Squeaky Clean or redundant-checkout classification for a non-Git project in MVP. A README alone is not evidence for safe archival removal.

**Small index.** Index bounded, local, root README.md text with a conservative initial cap (256 KiB, record truncation), root name and parsed heading; optionally README.rst/README.txt/plain README as secondary formats with deterministic priority. Use SQLite metadata columns for root, dates, provenance, Git state, license, and freshness; FTS5 for names and README text with safe tokenized queries, title/folder-first ranking, snippets and prefix search. Add trigram or a normalized name substring fallback only if real queries justify it (explicit short-query fallback). Track status per root, provenance per project. Detect common root LICENSE, LICENCE and COPYING variants; show SPDX identifiers only when a known match is supported. Separate missing, unrecognized, conflicting, custom and unreadable evidence. A GitHub label or a filename alone is not a license determination. Do not index source, PDF bodies or dependency contents. Treat README as untrusted text; sanitize display, block HTML/JS and automatic remote images/navigation.

**Incremental refresh.** On first selection, discover via directory entries and bounded metadata rather than opening all files. Persist supported directory and file identities, README/license size + mtime and optionally a content digest of these few documents. On warm start query saved catalog immediately and queue bounded refresh; stat known metadata paths and check Git HEAD/index/ref state via Git, not assumptions about loose refs. Use debounced filesystem notifications as dirty hints for parents/README/license; flush on rename/deletion and reconcile after overflow, down time, unavailable root, or explicit rescan. Directory mtime does not detect every edit in descendants. A same-size/same-mtime rewrite can defeat the shortcut: forced refresh re-reads bounded docs. Never require full-tree hashing to search or update the library. A targeted metadata walk of selected projects is unavoidable when exact source activity or action safety is requested; keep it out of ordinary search. Consider NTFS USN later only if real measurements justify the complexity and supported permissions. Store cache under %LOCALAPPDATA%/com.echozed.projectarium, not inside scanned projects; store durable user preferences separately from rebuildable SQLite; offer Forget Root and remove its indexed content.

## 3. Activity is a ranking signal, never permission

Record distinct timestamps: last Git commit (committer time, scope shown), last observed meaningful source-file write (mtime), last scan, first discovered, and optionally watched event since indexing began. Label remote/history coverage, fresh vs stale, and unknown. A recent clone or rebuild can mislead; a dirty working tree can be old. Don’t infer “last opened.” Show all projects by default. Older uses a strict cutoff of six calendar months by default. Compare the latest source or commit date to the cutoff, including work years earlier. Label a permitted folder-date fallback as limited evidence. Keep unknown dates separate and local changes visible. Run checks in the background. Leave precise commit-range queries to the CLI.

During background activity checks, use metadata on tracked paths plus relevant nonignored untracked source paths (exclude generated folders, .git and recognized artifact trees). Count distinct changed paths with mtime in the N-month window and expose Git activity separately, with scope such as HEAD plus local branches. If showing commit-path activity, use NUL-safe parsing, handle renames/merges deterministically and deduplicate paths; never add overlapping filesystem and Git counts without deduplication. Initial configurable defaults: 6 calendar months, 0 recent source paths and no recent reachable local commit = Dormant; 1–3 recently touched paths = Low activity, with recent Git work surfaced separately and capable of moving the item to Review. Unknown, shallow/incomplete history, unreadable paths or unsupported checkout features lower confidence rather than implying zero. Staged, unstaged, untracked and ignored local-only data show their own badges and independently block certain actions. README-only folder activity uses opt-in bounded metadata walking; no Git claims.

## 4. Four separate operations

All write actions use the same sequence: **plan → review → fresh revalidate → explicit apply → receipt**. Use one versioned, read-only-to-the-UI batch manifest across selected roots, with stable operation ID and expiry, file/group decisions, exclusions, evidence, Git/index identity where relevant, and per-project progress. Unknown paths block execution, don’t silently grow the plan. Only verified build artifacts start selected. A fully verified ordinary draft can be confirmed in one step. All other moves require separate review. Aggregate sizes lazily, distinguish apparent bytes from disk actually reclaimable (hard links, sparse files, allocation); show unknown until measured. Revalidation uses current metadata and selection rather than cached catalog. For opaque directories, either inspect actual selected contents for ownership/protection/changes or refuse; root identity alone is not proof. Block or report races Windows APIs cannot safely close; no claim of atomic file-tree deletion. Run operations serially per physical project and report partial results honestly. PA-7.5 supersedes the earlier quarantine-only rule solely for verified generated output. Squeaky Clean and checkout removal remain recoverable.

1. **Artifact cleanup.** Detect .venv/venv via pyvenv.cfg, node_modules via package/workspace context, Cargo target via Cargo workspace context. Show actual resolved paths and permit only in-root owned artifacts verified safe. Do not run package managers or follow configurable target/cache destinations outside the project; never touch shared CARGO_HOME, registry/git caches, vendored source or a dependency store shared by other projects. Recognized dependency and build folders are deleted as whole units: junctions and symbolic links inside are removed as links (never followed), hard-linked files lose only this name (2026-12-19). Tracked descendants, nested repositories, open handles, inaccessible branches, cloud placeholders and other reparse points block. Preserve tracked files even when ignored by a rule.
2. **Squeaky Clean.** Preview artifact cleanup plus **untracked** files ignored by the repo's root and nested .gitignore rules. Respect ordinary precedence/negation and tracked-file immunity; global excludes, .git/info/exclude and protection rules are not delete authority. Expose rule/path provenance. Use NUL-safe Git-backed classification plus conformance fixtures or an equivalent implementation proven against Git; standard excludes are useful for discovery but not sufficient for attribution. Do not equate the result to blindly running git clean -X or -x. Ignored local data (dotenv, keys, IDE configs, recordings, local DBs, ad-hoc output) is preserved or requires explicit path-level disposition; never classify it disposable from ignore alone. For reference clones under a confirmed repo-local ignored reference path: suppress discovery, list in the preview as a separate group, and allow removal after review only when each clone passes local/remote recoverability checks or gets a verified recovery archive in a later phase. Unknown, dirty or local-only reference clones block that action or stay in place. Track the preserve exceptions so “Squeaky Clean” never claims it removed everything when it did not.
3. **Archive.** Build an archive of the post-clean *view*, excluding only approved disposable paths. Do not destroy files first. Include retained working-tree content (including intended local-only data) and self-contained .git metadata if applicable, with a manifest and content digests. Stage ZIP/ZIP64 on the selected destination filesystem, do not overwrite, test path portability, verify by extracting into an empty isolated directory with secure entry rules and comparing digests, and check Git HEAD/refs and relevant status for supported ordinary repos. Validate source before and after packing and at removal time; changed trees take another review. Reject external Git dirs, alternates, incomplete/shallow/promisor/LFS dependencies, linked worktrees, submodules, special files, links and unsupported NTFS metadata in v1 unless a first-class preservation test proves support. Block unsafe filename collisions, traversal and accidental archive self-inclusion. Protect potentially sensitive metadata in archive and receipt; no upload. Handle locks, size limits, disk full, cancel and interrupted recovery. Publish atomically within destination volume where supported; a complete, verified archive is not permission to remove the original. First release stops there. Later offer separately confirmed quarantine/removal after successful verification and source revalidation. Archive retention and restore are visible operations, not implicit expiry.
4. **Remove redundant checkout.** Suggest, never auto-delete. Distinguish “local refs suggest redundant” from “remote verified at [time]” and “unknown.” Assess all local branches, tags, stashes, reflog-only or dangling work, detached HEAD, registered worktrees, staged and unstaged edits, ignored and untracked local data, submodules/LFS and repository config/dependencies. Default to blockers when evidence is incomplete. A dry read of locally cached remote-tracking refs is advisory. Optional explicit verification uses approved remotes/transports and a separate sandbox checkout or temporary object store: advertised IDs alone do not prove ancestry or restorability. Compare graph/content, account for remote ref movement, and never mutate the source repo for verification. Squash-merged commits may show as unique; accept conservative false negatives rather than treating code similarity as proof. Use same review/revalidation, default to quarantine and prove restore; do not ship actual folder removal until release gates pass.

## 5. Work packages and exit gates

| Milestone | WBS ID | Owner / package | Release gate |
| --- | --- | --- | --- |
| M1 Catalog | PA-1.1 | Discovery: root rules, Git identities, ignored reference, README fallback | Fixture parity, overlapping roots, Windows path checks, no project writes |
| | PA-1.2 | Index: bounded read scope, FTS5, incremental refresh and status | Old-vs-new query correctness, create/rename/delete/overflow, no source-content reads |
| | PA-1.3 | Desktop/CLI: search, preview, date/license filters; lead wires contracts | Real desktop + CLI on synthetic fixture, search usable during refresh |
| M2 Evidence | PA-2.1 | Git/activity: configured windows, confidence and dirty-state separation | Old dirty repo, recent copy, a few recent paths, shallow/detached cases classified correctly |
| | PA-2.2 | Safety: immutable plan, protect exclusions, artifact/ignore preview | Same real-Git ignore fixtures, blocked tracked/unknown/no-access cases, no writes |
| M3 Reclaim | PA-3.1 | Actions: supported artifact apply, confirm/revalidate/receipt | Windows targeted apply only on fixtures; drift leaves new file intact, safe item succeeds |
| | PA-3.2 | Actions/Git: Squeaky Clean, reference handling | Global-only exclusions protected, tracked descendants retained, reference unique work blocks |
| M4 Preserve | PA-4.1 | Archive: filtered ZIP/ZIP64, verify, restore, catalog receipts | Restored local-only files byte-identical; corruption, disk-full, path collisions, canceled write leave original intact |
| M5 Remove | PA-5.1 | Git/actions: redundant evidence and optional quarantine/removal | Proof from a throwaway remote, stale refs and squash false negative, failed recovery never removes source |
| | PA-5.2 | Lead/QA: Windows packaging, installer/config persistence, recovery docs | Tested native Windows installer around preview, restore and app upgrade; Linux core tests separate |

M1 is the earliest useful release; M2 can ship as a preview with all destructive controls absent. Scope a feature file per major behavior; keep medium-specific tests (locks, Windows path comparison, Git filenames, physical identity, cross-volume staging) in separate fixtures. Benchmark three passes (cold, warm, one changed README) on deterministic synthetic trees and optionally a separately authorized read-only fixture of real size. Suggested budgets to validate: local search p95 below 150 ms on 1,000 indexed projects, UI shows scan/cancel within 250 ms, unchanged normal refresh reads zero unchanged README bodies, incremental README edit visible within 2 s while watching. Capture directories visited, bytes opened, Git subprocess count and hardware. Prior Python cleanup's roughly 37 s/126k directory scan is a diagnostic reference, not a baseline to claim speedup against; measure comparable jobs. Initial success includes zero accidental source writes, not merely a fast scan.

## Research and local references

- Two of the owner's earlier desktop apps are local references for React/Tauri, local cache and browse/refresh interaction. The October 2026 Python cleanup tool is prior art for progress, manifests, and the tracked-descendant regression, not code to copy wholesale.
- [Git ignore scope and precedence](https://git-scm.com/docs/gitignore), [ignore rule provenance](https://git-scm.com/docs/git-check-ignore), [Git clean and nested-repo protections](https://git-scm.com/docs/git-clean), [NUL-safe porcelain status](https://git-scm.com/docs/git-status), [index vs untracked listings](https://git-scm.com/docs/git-ls-files).
- [Git worktrees](https://git-scm.com/docs/git-worktree), [remote ref advertisements](https://git-scm.com/docs/git-ls-remote), [ancestry](https://git-scm.com/docs/git-merge-base), [limits of Git bundles](https://git-scm.com/docs/git-bundle). Bundles do not substitute for working-tree recovery.
- [SQLite FTS5](https://www.sqlite.org/fts5.html), [Windows change notifications](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-readdirectorychangesw), [Windows change journals](https://learn.microsoft.com/en-us/windows/win32/fileio/change-journals), [SPDX list](https://spdx.org/licenses/), [Cargo build cache vs Cargo home](https://doc.rust-lang.org/cargo/reference/build-cache.html), [Cargo Home](https://doc.rust-lang.org/cargo/guide/cargo-home.html), [Tauri capabilities](https://v2.tauri.app/security/capabilities/).


## M1 implementation decisions

PA-1.1 uses Git plumbing and NUL-delimited ignore queries. Nested discovery covers at most six levels and 1,024 directories per checkout. Results describe that scope.
PA-1.2 schema v1 integrated from index/schema.sql. Partial scans can add confirmed siblings as stale. Only complete passes prune and advance generations.
PA-1.3 uses a shared local service, a typed native directory picker and validated ID-based Explorer navigation. Native verification requires an interactive Windows desktop.

The Windows M1 walkthrough and benchmark passed. See status.md for scope and limits. Installer verification remains in PA-5.2. M2 read-only work was authorized separately.

## M2 implementation decisions

PA-2.1 uses an on-demand UTC calendar window (default six months, range 1–120). Distinct source mtimes and reachable HEAD plus local branch commit times remain separate. Activity assessment is session-only and invalidates on refresh or window change. The source walk and history each cap at 100,000 entries. Missing evidence reduces confidence. Unstaged means possible drift based on index size and mtime. It cannot verify content equality.

PA-2.2 exposes separate Artifacts and Squeaky Clean reports. Every review item remains unapproved. Inspection uses untracked status, rule provenance, tracked immunity, local context markers and descendant metadata. The engine protects shared caches, secrets, local data, unknowns and references. Versioned snapshots contain per-checkout HEAD and staged-index fingerprints, a content-derived ID and 15-minute expiry. They exist only in memory and JSON output. No execution API accepts them.

M2 verification passed on the disposable Windows fixtures described in [status](status.md). The subsequent M3 authorization covers explicit selections and disposable mutation tests only.

## M3 implementation decisions

PA-3.1 authorized separately after M2. Rust retains one expiring draft per app session. A new draft invalidates the previous operation. The final review binds opaque file IDs and an exact phrase. Windows NTFS moves only selected verified files to a new same-volume quarantine, with a write-ahead JSONL ledger. Directory trees, arbitrary libraries and unrecognized content are preserved. Windows service and desktop fixture gates passed. The read-only CLI has no apply route.

PA-3.2 adds a separate Squeaky Clean review after the PA-3.1 gate. Only four scratch filenames qualify beyond the artifact policy. Rule provenance must survive a second check with the file handle pinned. The current index and HEAD both protect tracked paths. Reference checkouts remain blocked. No purge, archive or removal capability is included.

Desktop browsing uses the shared Iconarium and Assetarium graphite palette, adjustable project tiles, optional filters and details, plus a persistent status strip. Folder initials and colors are visual aids only. Checkout IDs remain authoritative.

Windows M3 integrated verification passed on disposable fixtures. See [status](status.md) for results and remaining limits. PA-4.1 was authorized separately after that gate.

## M4 implementation decisions

PA-4.1 uses one reviewed checkout at a time. A five-minute, one-use draft offers omission only for individually approved ignored M3 artifacts. Retained bytes include local-only work and ordinary self-contained Git metadata. Compare an entire second source snapshot before packing and another after extraction. Check the ZIP layout, manifest, SHA-256 digests, HEAD, refs, index, tracked worktree state, nonignored untracked names and object connectivity. The ZIP, manifest and receipt are staged together and published by a non-replacing Windows rename. Restores use their own new directory. No automatic retention expiry or removal action.

The private catalog home is the archive and restore destination. Archive history remains available after forgetting the root. Interrupted staging entries are reported separately. No archive or restore command accepts a destination path from the frontend. The catalog CLI remains read-only against projects.

Add opens the native folder picker directly. New roots default to Git boundaries with both opt-ins off. Existing settings are preserved. Advanced discovery settings are available after selecting a root.

The PA-4.1 Windows fixture gate passed. See [status](status.md) for actual verification and remaining recovery limits. PA-5.1 below adds a separate review for redundant copies.

## Follow-up work after M4

### PA-4.2 · Finding old projects and related checkouts

The desktop checks fresh projects automatically in the background over a shared calendar window. It shows progress, coverage, quiet counts and a separate possible-local-changes filter. Dormant and Low results sort by oldest known signal with missing dates last. Unavailable, unchecked, partial and unknown results must stay distinguishable. A copy can change timestamps. Neither age nor the absence of a badge proves safety. The CLI retains the HEAD range for precise queries.

The [detection register](detections.md) distinguishes delivered signals from future targets. Acceptance scenarios cover [observations](../features/observations.feature), [protected locations](../features/protected-locations.feature), [review](../features/deliberate-review.feature) and [automation](../features/read-only-automation.feature).

| Question | Evidence and presentation |
| --- | --- |
| Where is my only copy? | Identify no remotes, remotes without origin, unreadable remote configuration and a local-only destination separately. Highlight staged, possible unstaged and untracked changes already assessed. Add stash, local branch, unpushed-work hints and missing upstream badges. Never treat stale tracking refs as remote proof. |
| Which folders are related? | Keep current worktree, nested repository, submodule and bare distinctions. Add possible same-origin groups using a local keyed fingerprint of sanitized host, port and case-preserved path. Drop credentials, tokens, query and fragment. Treat aliases, rewrites and ambiguous endpoints as unknown. Keep every checkout ID. |
| Which projects lack Git? | Keep opt-in standalone README projects. Consider manifest-only roots such as Cargo.toml, pyproject.toml, package.json, solutions and game-engine markers. Suppress dependency, vendor, fixture, workspace-child and generated trees. Recognize copied or extracted snapshots without assuming duplication. |
| Which ones need special care? | Surface keep protection, broken Git pointers, partial or shallow clones, LFS, incomplete scans, cloud placeholders and shared stores. Show archive history and whether the source has changed since verification. Add approximate recoverable artifact size as a separate sort, with uncertainty visible. |

### CLI and MCP roadmap

No additional write interface is authorized. Use the same Rust policy and typed IDs across interfaces. Use a local stdio MCP server with an explicit read-only tool allowlist scoped to roots the user has enabled for it. Treat project text as untrusted data. Return bounded fields and opaque IDs by default. Exclude raw remotes, absolute paths, README bodies, environment data, ignore patterns and Git config unless separately authorized and necessary. Never expose process execution, arbitrary paths or generic filesystem tools. No network operation is required.

| Capability | CLI | MCP first release |
| --- | --- | --- |
| Inventory | Existing root configuration, scan, search, detail, assess and preview. Bulk observations include activity and related-checkout fingerprints. | Search indexed projects and return bounded summaries, activity evidence and coverage. No root changes or rescan. |
| Archive | Read-only counts, receipt list and checksum checks are available. Later consider interactive create and restore with reviewed source, omissions, destination and explicit confirmation. Use a new output path and verify before publication. | Return read-only inclusion counts only. No staging, extraction, creation or restore. |
| Cleanup or removal | Keep previews only. Any future execution should require fresh in-person desktop approval, an expiring exact selection and revalidation. No unattended flags. | No move, apply, delete, purge, marker changes or approval tokens. A later handoff may open desktop review only after a separate safeguard decision. |

Acceptance requires negative tests for unknown commands, unapproved roots, path substitution, fabricated approvals and instructions embedded in README text. Compare source hashes and ensure read-only operations publish no plans executable by a different interface.

### Keep protection and Windows boundaries

Implemented in the quarantine engine, `.projectarium-keep` is a presence-only veto. Check the target directory and ancestors at review and immediately before each move. A link or unreadable marker blocks the action. Never create or remove the marker automatically. Any future folder removal must also reject markers anywhere in the proposed subtree, including ignored paths. A missing marker is never permission. All destructive operations require the user's explicit confirmation.

Windows scan policy and ongoing regression targets

- Hard block actual OS, install and managed data trees including Windows, Program Files (both architectures), ProgramData, WindowsApps, System Volume Information, $Recycle.Bin, Recovery, boot and EFI directories, other profiles and Projectarium storage. Match actual protected locations and volume-relative system paths, never arbitrary matching project names. Use [Windows Known Folders](https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid) and physical ancestry, including directly selected and overlapping roots.
- Exclude profile-wide scans, AppData, system and user temporary trees, credential stores and tool caches. Skip dependency, build, vendor and package-store descendants. Do not follow junctions, reparse points or cloud placeholders. Block nested explicit selections under protected locations. A legitimate workspace named Windows elsewhere should still work.
- Allow deliberate selection of ordinary local workspaces in Documents, Desktop, Downloads and fully local sync folders. Do not hydrate remote-only content. Treat sync-managed storage as inventory-only until separately reviewed.
- Apply the same policy to root registration, watcher registration, discovery, enrichment, old index results, CLI, MCP and action revalidation. Test using injected synthetic known folders, case variants, direct registration, aliases, overlaps and late changes. Never scan actual system paths to test it.

## PA-4.3 · Large catalogs and deliberate selection

See [large catalog scenarios](../features/large-catalog.feature). Automatically check current rows after background scans. Rank local work and uncertain backups before housekeeping. Select all applies to the current filtered list once. Review cleanup in groups up to the existing limit. Archive selected projects sequentially with explicit approval for each. No new execution API. Benchmark discovery and enrichment separately on disposable Git fixtures. Permanent deletion stays disabled.

The accuracy fixture and confirmed desktop queue passed. Profile warm discovery costs next. Preserve the current quarantine, archive and read-only automation boundaries.

Ranked observations occupy a collapsible, independently scrolling area above details in the right pane. Selection and reviewed batch actions stay with the matching results.

## PA-4.4 · Faster scans and project settings

Measure warm Git invocations, full Git signals and UI latency against PA-4.3. Preserve live ancestry, marker checks, history quality and read-only inventory. Default to all projects. Move age and automatic evidence preferences into settings. Keep verified bundles in a dedicated catalog archive directory with legacy receipt support. Same-origin checkout removal remains a separately gated proposal.

The [settings scenarios](../features/project-settings.feature) cover older projects, recent work and archive history. The managed Archives location keeps new bundles together and avoids directing files into a scan root. Later relocation would need independent destination validation and durable receipt lookup.

Origin equality and age can suggest a review. Neither proves redundancy.

PA-4.4 passed the Windows fixture and accuracy gates. New processes still resolve uncached commit times. Next performance work should measure cold discovery and large histories independently. Keep the removal gate separate.

## PA-5.1 · Recoverable removal of one redundant checkout

[Contract](contract.md) · [Scenarios](../features/removal.feature) · [Recovery instructions](../README.md#your-data)

Require two independent local checkouts with matching origin, clean raw content, matching attached HEAD and branch/tag tips, and survivor history containing every source object. Test against disposable clones of a local bare repository, including tracking-only evidence and equivalent trees with different histories. Never assume an advertised remote can restore anything. Online verification remains outside this package.

Require a complete current archive and a fresh test extraction during review and apply. Bind a single five-minute typed approval to both identities, paths, contents and the ZIP. Recheck root policy, keep markers and membership before an identity-bound Windows rename. Preserve an authenticated journal, recover only to the vacant original location and keep separate ZIP recovery available. No purge, unattended removal or batch approval.

PA-5.1 passed the Windows disposable fixture gate. PA-5.2 remains a separate Windows installer, upgrade and recovery gate. See [verification status](status.md).

## PA-5.2 · Windows package and upgrade recovery

[Installer scenarios](../features/windows_upgrade.feature) · [Install and recover](../README.md#install)

Package the desktop and CLI together using offline, per-user NSIS. Keep program files separate from all user state. Reject unrecognized directories, busy files, replaced executables and downgrades. Uninstall only known program files. No project purge, network operation, automatic update or release publication.

The local gate uses two same-source versions with different product resources, disposable install paths, isolated WebView2 data and independent Git clones. Exercise preview, archive and quarantine under the baseline. Upgrade with the app closed. Check persisted settings, root configuration, key, receipts, archive, survivor and quarantined tree. Confirm a separate ZIP restore and recovery to the original folder in the installed candidate. Check the CLI for identity continuity. Keep the gate separate from ordinary development tests via just installer-check.

PA-5.3 covers signing, interruption testing and compatibility with a retained build. See PA-I15. Permanent deletion remains disabled.

## PA-5.3 · Release hardening

[Acceptance scenarios](../features/release_hardening.feature) · [Release checks](development.md#qualify-a-windows-candidate)

- Keep the retained 0.2.0 setup, verify its recorded hash and test the 0.2.1 candidate with the actual installed desktop and CLI.
- Stop a fixture installer after moving one old file, publishing one new file and publishing the complete set before cleanup. Preserve every partial directory and require a new program directory. Restore from ZIP and recover a quarantined checkout across the interruption.
- Separate unsigned development output from explicitly requested signing. Reject missing, untrusted, mismatched or untimestamped signatures. Verify the signed package and the installed payloads.
- Require a clean disposable Windows machine and a successful trusted signing run before distribution. A host rehearsal cannot satisfy these external checks. No remote sync, publication or permanent deletion.

## PA-6.1 · Review older projects and duplicate checkouts

[Scenarios](../features/project_triage.feature) · [User guide](../README.md#use-it)

Group checked checkouts by their private origin fingerprint after search and root filters. Put possible changes first, then local work signals, then oldest known dates. Keep the total group size when narrowing to older copies. Distinguish age from possible changes and backup status. Scope group selection to visible members and clear it on filter changes. Keep observations in the inspector, all projects as the default and all execution gates unchanged.

Verify deterministic grouping and the Windows desktop using disposable repositories, including different file and commit dates, multiple origins, one uncommitted copy, a singleton and a project without a remote. Include narrow-window checks and dismissed archive and cleanup reviews. No signing or release work in this package.

## PA-6.2 · Persistent keepers and archive candidates

[Scenarios](../features/keeper_review.feature) · [User guide](../README.md#use-it)

Confirm one independent keeper per supported origin in private storage. Exclude it from bulk selection and require it as the survivor at both retirement gates. Verify restart, replacement, clearance, stale approvals and tampering. Keep protection from file cleanup separate.

Include older review candidates with reliable date coverage, label limited estimates and test full ZIP round trips before the first commit. Extend opt-in folder detection conservatively. Distinguish retained or added bytes from the observed change in available disk space. Exercise the native UI and CLI on disposable fixtures. No permanent deletion, installer or signing work.

## PA-6.3 · Include an individual non-Git folder

[Scenarios](../features/individual_folder.feature)

Add one selected project independently of root discovery. Verify persisted scope, overlap, offline and changed identities, Git and protected exclusions, bounded indexing, confirmed archive and catalog-only forgetting. Exercise the actual native picker and CLI on disposable fixtures.

## PA-6.4 · Explicit relinking and concise cleanup

[Scenarios](../features/relink_cleanup.feature). Verify a moved individual folder by physical identity, confirm before updating the catalog and check restart, cancellation, overlap and unsafe substitutions. Present cleanup at the level being moved with optional evidence and receipts. Verify red flags, no-commit cases, changed trees, tracked descendants and protected paths. Only disposable fixtures. No purge or signing.

## PA-6.5 · Whole build and dependency folders

[Scenarios](../features/artifact_folders.feature). Expand Windows cleanup for Cargo, npm and Python environments. Offer a single folder choice, aggregate size and receipt. Use repository ignore rules to discover other candidates in Squeaky Clean. Require positive ownership evidence, preserve unknown and protected contents, revalidate the full tree and quarantine only. No execution of project code. Use disposable fixtures exclusively. Windows gate passed for the supported layouts. Additional package manager versions need new positive and negative fixtures before widening these rules.

[Node navigation](../features/project-grid.feature) supports right-click and keyboard access to saved paths and verified Explorer navigation. Check keyboard dismissal, copied values and physical identity replacement using disposable roots.

## PA-6.6 · Routine build cleanup

[Scenarios](../features/routine_build_cleanup.feature). Expand positive and negative coverage for three managers. Keep ordinary review compact, with optional evidence. The initial branch gate now accepts verified regular staged blobs while preserving every indexed path. Check initial Git projects, archives, protected files and drift using disposable projects and native controls. Permanent deletion remains disabled.

## PA-6.7 · Recommended cleanup

[Scenarios](../features/recommended_cleanup.feature). Broaden npm, Python and Cargo coverage with disposable fixtures. Verify defaults, opt-out, single confirmation, changed plans and protected work through the Windows app. Windows gate passed for supported layouts. See [evidence](status.md#pa-67-recommended-cleanup). No purge.

## PA-8.5 Windows review and gap closure

Four [reviews](reviews/2026-12-gaps/usability.md) put reclaimable output and nested recycling first, with protection a release gate for every unit. Then correct discovery and confirmation text. The issue register starts this round at PA-I46.

- Space owns preview/src/walk.rs and lib.rs, catalog/tests/generated_units.rs and docs/indexing-rules.md for marked Godot, CMake and custom Next units (I47). Gate on positive and lookalike Git fixtures and repeat all 18 measurements.
- Safety owns catalog/src/trees.rs, quarantine.rs and catalog/tests/cleanup_flow.rs (I48–49). Prove private data survives both modes and guard the final recursive walk.
- Discovery reviewer owns two consecutive packages. First Windows shell paths in catalog/src/recycle.rs and review clarity in ui/main.tsx (I46, I51). Then discovery/src/lib.rs, discovery/tests/local.rs and catalog/src/lib.rs rules version (I50). Gate on shell parsing and exactly 309 expected projects.
- Lead owns integration, verification/walk.mjs, features, shared contracts and registers. Space integrates rule text supplied by the other owners to keep a single writer. Gate on fmt, strict Clippy, workspace tests, UI and isolated desktop builds and all 13 walks. Defer ambiguous caches, saves and weaker markers.
- I52 joins the Windows path package. The discovery reviewer also owns catalog/src/policy.rs for interior spaces in ordinary ignored-file parents. Keep device, traversal, shared and private names blocked. The lead tests both nested cases in the native walk.
- Integration for I51 belongs to the lead in catalog/src/actions.rs and the combined receipt assertion in catalog/tests/cleanup_flow.rs after safety handoff. Return the projected Recycle Bin flag on the review copy only, keeping pending quarantine actions unchanged.

PA-8.5 closed for the selected layouts on Windows. [Integrated results](status.md#pa-85-integrated-windows-gate) cover all four reviews and the walk retry. Next, measure large-tree confirmation in release mode, test late changes and provider placeholders (I54), and add fixture-backed recognition for the remaining ecosystems (I47, I53).

## PA-8.6 · Generated output and nested repositories

Goal for the next test build is to reclaim common generated output in one confirmation without widening deletion to source, local data or an embedded repository. PA-I47, PA-I53 and PA-I54 remain the backlog. The lead owns this sequential package.

1. Protect bare Git repositories anywhere in whole output units. Use real Git to reproduce, then require a blocked review in both modes and repeat checks before removal (PA-I55).
2. Add the first PA-I47 layouts with strong evidence. Require a matching .NET project and generated files for bin and obj, Gradle configuration plus compiler and archive output for build, and Dart package metadata and compiler output for Flutter. Reject mixed and linked marker paths. Exercise both review modes, apparent bytes, a changed marker and actual confirmation in disposable Git projects. Keep discovery unchanged.
3. Verify through the native actions walk, all 13 walks, workspace tests, strict Clippy and formatting. Keep the owner app running. Record synthetic results and residual gaps before handoff.

Next slices in order
- Extend coverage to Flutter app builds, Vite dist, Unity Artifacts, Unreal Intermediate and DerivedDataCache, and more CMake and Next layouts. Require reliable origin markers and negative fixtures for source, editor data, local saves and customization. Exclude Unreal Saved.
- Investigate Yarn PnP offline cache provenance (PA-I53). Keep offline-only packages and checked-in archives protected.
- Measure release-mode confirmation on the 40,000-file and 35-project fixtures before changing the repeated Git and filesystem checks. For PA-I54 test partial receipts, handle identity during replacement, and a disposable live provider. Preserve revalidation.
- For the next usability pass, distinguish apparent size, shared storage and the estimated allocation reclaimed in the review and receipt. Give a specific explanation for rejected output layouts.

Integration addition for PA-I56. The new compiler units must contribute their byte totals to the restart stamp because an in-place rewrite need not update a parent directory timestamp. Reuse the layout metadata already collected. Gate on unchanged restart, one resized nested DLL and a fresh review. Leave the fast paths for other generated trees alone.

PA-8.6 closed for this first set of compiler layouts. [Windows checks and test guidance](status.md#pa-86-windows-compiler-and-safety-checks) cover the selected fixes. Prioritize batch latency and repeatability (PA-I57) before broader recognition. Measure the review, revalidation and removal stages separately under quiet and busy conditions without weakening safety checks.

## PA-8.7 · Deep clean preparation

Measure from opening Deep clean to an enabled review separately from confirmation. Use a synthetic Windows Git project with whole units, ignored folders, a nested repository and private settings. Time the catalog independently on pnpm junctions and a 40,000-file tree. The lead owns this sequential change. Share Git evidence within a single draft, reduce duplicate metadata work, and preserve fresh checks at confirmation. Retain all eligible folders, sizes, vetoes and dispositions. Run real Git regressions and the native review benchmark, then verify the action path. No owner checkout is needed for the synthetic measurements.
PA-8.7 [synthetic gate](status.md#pa-87-deep-clean-preparation-measurements) passed. Follow up on PA-I58 with a named layout. Measure multi-project queueing and alternative-mode prefetch separately before increasing concurrency.

## PA-8.8 · Reuse cleanup inventory
Windows synthetic baseline 1460 ms for an 18-item Deep clean. Target warm preparation under 200 ms and under 250 ms for 40k files. Measure separately from confirmation. Preserve live validation and separate modes. No discovery changes.
- A lead owns catalog actions, inventory, index storage, model, integration, docs, features, justfile and catalog benchmarks.
- B watcher agent owns catalog/src/watch.rs and catalog/src/dirty.rs. Record changes before debounce, support per-folder reuse and fail closed on gaps.
- C journal agent owns catalog/src/journal.rs and catalog/Cargo.toml Windows features. Probe without elevation and replay bounded changes with conservative discontinuity handling.
- D desktop agent owns desktop/src/main.rs, ui and verification/walk.mjs. Surface freshness, background refresh and repeat-open measurements.
Gate on unchanged, changed, restart, overflow and stale confirmation fixtures plus workspace and isolated desktop walks.

PA-8.8 follow-up. The [Windows measurements](status.md#pa-88--saved-cleanup-reviews-on-windows) separate the cold, warm and restart cases. Prioritize the cold batch and confirmation path in PA-I58. Profile Git process launches, duplicate walks during live validation and the cost of journal capture on large outputs. Keep fresh confirmation and bounded fallback. Check the actual owner layout only when explicitly named.

PA-8.8 A–D integrated. Both warm preparation targets passed on synthetic Windows fixtures. The cold and confirmation timings remain open under PA-I58. Keep the release installer gate separate.

## PA-8.9 · Faster change checks and whole-folder cleanup

Use PA-8.8 review timings and a repeatable 40-repository startup probe. The owner wants generated package trees treated as units and already absent output treated as success. Keep independent Git, link, placeholder, location, nested repository and keep-marker checks. Ordinary data and ignored files stay protected.
- Startup owns catalog/src/analysis.rs, catalog/src/lib.rs, index/src/lib.rs and startup tests. Remove package descent from change stamps, measure catch-up stages and avoid repeated database work.
- Desktop owns ui and verification/walk.mjs. Stabilize list geometry while loading sizes, show saved estimates and verify startup with a fixture.
- Completion owns new catalog/src/actions/absent.rs and new catalog/tests/absent.rs. Verify safely absent generated directories and reconcile the reviewed selection. Lead wires calls and receipts.
- Lead owns remaining files, inventory and preview fast paths, confirmation integration, policy, observability, rules, fixtures, justfile and docs. Recheck changed and protected cases and compare timing before and after.

PA-8.9 integration. Retain the active watch and matching project stamp for age-independent Clean estimates. Require fresh matching when using restored evidence. Only an independently verified missing generated leaf counts as complete. Preserve the reviewed IDs in the receipt. Treat manifest-backed tool output as a unit while protecting ordinary database families. No discovery classification or schema change.

## Confirmation performance · PA-I58

Measure Git command counts by operation without collecting paths or command arguments. On a four-checkout Windows fixture, confirmation alone launched 136 processes in each mode. Start with repeated tracked-path and revision queries inside a single live inspection. Keep the index and HEAD checks at mutation, the pinned parent chain and the final tree comparison. Compare the 35-project wall clock, first background checks and changed-file refusal alongside the call count. Recheck junctions, changed Git state and mixed absent selections before widening reuse.

## PA-8.10 · Fewer scans and a stable cleanup workflow

Planned, awaiting baseline. First trace startup, idle, bursts of writes, cleanup, scheduled scans and explicit refresh from watcher through desktop. Count checks, tree walks, Git launches, cache hits and reasons for misses by trigger. Compare with PA-8.9. Decide the next scheduled scan interval from measurements. The owner requested less frequent work and did not specify an interval.

Proposed ownership for parallel work. Confirm the split before implementation.

- **Change detection (PA-I66, PA-I67)** owns `catalog/src/watch.rs`, `catalog/src/dirty.rs`, `catalog/src/analysis.rs`, `catalog/src/lib.rs` and startup tests. Invalidate unsafe evidence immediately. Coalesce ordinary changes by checkout until the next scheduled or explicit scan. Preserve pending work across restart, pause and failed passes. Check coverage, stamps and identity before expensive work. Exercise missed events, replacements, nested edits, external hard links and journal gaps. Require zero redundant full scans or Git sweeps during unchanged idle periods and one targeted refresh for one ordinary edit.
- **Cleanup (PA-I58, PA-I66)** owns `catalog/src/actions.rs`, its submodules, `catalog/src/evidence.rs` and inventory tests. Derive remaining estimates from successful receipt entries by identity and queue reconciliation. Clear verified absent units with zero reclaimed bytes. Retain failed, skipped and unselected candidates. Avoid double counting overlapping scopes. Mark uncertain estimates stale. Reduce repeated Git calls within a live check and keep fresh pre-mutation validation.
- **Desktop (PA-I64, PA-I68, PA-I69)** owns `ui/`. Reserve space for the largest supported text and controls in both panes. At fixed viewport and text scale, transitions through pending, active, Pause, Resume checks, completion and errors must leave adjacent content in place. Add one quick filter using the configured inactivity threshold and saved cleanup estimates, largest first with oldest as a proposed tie-breaker. Keep protected or unknown bytes out of the estimate. Opening the filter must not launch reviews. Prototype right-click focusing the target and showing its details while preserving explicit batch checkboxes.
- **Lead** owns remaining files, shared contracts, persistence, migrations, desktop command wiring, justfile, BDD, docs and verification walks. Specify the dirty queue and receipt update interface before parallel edits. Check that UI listeners and cleanup callbacks cannot restart a scan loop. Capture pane coordinates at narrow and wide widths and increased text scale. Test keyboard menus, dismissal, mixed selection, partial cleanup, repeated receipts and restart. Run the gates in [handoff](handoff.md).

### PA-8.10 kickoff · confirmed ownership and shared interface

Confirmed 2026-12-20 before parallel edits. The working tree held only the staged PA-8.10 documentation. It is preserved.

Shared interface, written by the lead before agents start:
- `index::pending_add`, `pending_list`, `pending_clear` keep a `pending` table (created on first use, no schema version change). A mark has first and latest time in ms and the latest reason (`changed`, `metadata`, `cleanup`, `restart`). Clearing keeps marks changed after the pass began.
- `Catalog::mark_pending(ids, reason)` records the mark and drops in-memory reuse. `Catalog::pending()` lists marks. `Catalog::run_pending(progress)` handles marks now and returns the ids to measure again. `Catalog::cleanup_potential()` reads saved Clean (`output`) and Deep clean review totals without starting a review. Model types `PendingProject` and `CleanupPotential`.
- Desktop commands `pending_projects`, `cleanup_potential`, `check_pending`. Events: `analysis-pending` (immediate, ids, display only) and `analysis-changed` (only from a scheduled or explicit pass).

Ownership:
- **A · change detection (PA-I66, PA-I67)**: `catalog/src/watch.rs`, `dirty.rs`, `analysis.rs`, `lib.rs` (except module lines), `run_pending` in `catalog/src/potential.rs`, `catalog/tests/startup.rs` and a new `catalog/tests/schedule.rs`.
- **B · cleanup (PA-I58, PA-I66 receipts)**: `catalog/src/actions.rs` and `actions/`, `evidence.rs`, `policy.rs`, `trees.rs` and `trees/`, the `preview` and `activity` crates, `catalog/tests/inventory.rs`, `absent.rs`, `cleanup_flow.rs`, `generated_units.rs`.
- **C · desktop (PA-I64, PA-I68, PA-I69)**: `ui/` and new walk flags in `verification/walk.mjs`.
- **Lead**: `model`, `index`, `desktop/src`, `potential.rs` except `run_pending`, justfile, features, docs, integration and the standard walk gates.

PA-8.10 closed on the [Windows gate](status.md#pa-810--scheduled-checks-cheaper-confirmation-and-a-steadier-desktop). Next, tied to the measurements: retime the 35-project batch alone, since confirmation now spends most of its item time starting 8 Git processes; scan only a newly created folder instead of its whole root (about 104 Git each time); and check the Most space ranking with the owner on a real library before tuning it. Discovery classification did not change, so `catalog::RULES` stays 5.
