---
type: status
---
# Projectarium status

## Cleanup speed and background queue (after 0.3.2)

Measured on 0.3.2 code first. Eric's own cleanup receipts (read-only) showed 149 s for one 775 MB `node_modules`, 202 s for ten folders with a 10.4 GB `target`, and an 11.8 GB `build` that failed after 126 s with "Access is denied". The synthetic `just cleanup-speed` fixture (git npm project, 40,000 files, some read-only) reproduced that failure after 17 to 21 s: per-file read opens (antivirus scans) and the legacy delete call refusing read-only files. R6.35 opens each member once for deletion only and deletes with POSIX semantics that ignore read-only, in parallel: Confirm now finishes in about 7 s against 8 to 9 s for a plain delete. Scan 0.4 s, saved review 0.01 s, fresh review about 1.8 s.

R6.36: Confirm queues the cleanup and closes the dialog; a corner panel tracks queued, running and finished cleanups, with each receipt one click away. An update now waits for queued cleanups and stops indexing itself. The eight cleanup walks (`--actions --recommended --cargo-cleanup --dependency-cleanup --python-cleanup --continuity --individual --retry-root`) passed with the queue.

Startup on a copy of the owner's catalog (300 projects, `verification/startup-timeline.mjs`, nothing in the projects changed): cards in about 1 s. The startup change check lists every project's source tree; that costs about 12 s of disk time alone whatever the thread count, and about 25 s while the window's own checks run. Checks finished at about 28.5 s before and 27 s after R6.37 (one listing per project at a time, big projects split across threads). When folders of a location changed while the app was closed, that location is rescanned first, adding 15 to 20 s (seen once). R6.39 then lets reviews and running cleanups go ahead of those background checks (tested with a synthetic guard test; not timed on the owner's catalog). Skipping projects whose folders did not change was not done: editing a file does not change its folder's time, so it would miss real edits.

R6.38 brings One-Page's update flow (startup check, release notes, download progress, passive setup); `--update-notice` passed with the update commands answered in the walk's WebView. Installing a real update from a signed release is not yet tried.

For 0.4.0 release qualification, the pinned deletion handle retains alternate-stream and unsupported-attribute checks. A targeted fixture verified that a named stream survives while normal read-only package files can be removed. The update drain closes new work admission before waiting and rechecks the queue under the exclusive work gate. Signed updater metadata includes the changelog notes. The hosted installer rehearsal pins both the original 0.3.0 and current 0.3.2 baselines; actual signed in-app upgrade and restart are still separate. The earlier speed figures were measured before this release review.

## 0.3.1 release preparation

[Release dry run 51069800982](https://github.com/echozulucode/projectarium/actions/runs/51069800982) on 7de9d9a passed Windows tests, packaging, unrelated-destination refusal, missing-baseline refusal, fresh install and uninstall, exact released v0.3.0 baseline install and the in-place v0.3.1 upgrade. Installed Apps and launcher checks passed. Verification then failed comparing the desktop executable to the unpatched compiler output; signing and upgraded uninstall did not run. Tauri 2.12.5 temporarily patches the bundle type marker for NSIS and restores the unbundled executable after packaging. Extracting the exact local installer established that the files differ by exactly three marker bytes; the CLI matches unchanged. The revised expected SHA-256 substitutes only the unique documented NSIS marker, then requires equality of every byte. Local comparison against the actual extracted installer payload passed for both executables; a changed byte, missing marker and duplicate marker failed the checks. Rerun Release at the revised commit before tagging; do not claim signed in-app verification from this result.

v0.3.0 was published from 3992538. [CI](https://github.com/echozulucode/projectarium/actions/runs/50943288870), [CodeQL](https://github.com/echozulucode/projectarium/actions/runs/50943288385) and the [release build](https://github.com/echozulucode/projectarium/actions/runs/50955688371) passed on that revision. PA-I74 is resolved.

For the v0.3.1 candidate, checked the workspace and Tauri version agreement; corrected the README's outdated updater instructions; and inspected three native WebView2 screenshots made with synthetic projects, paths and archive content. Fresh disposable Windows cleanup and archive browser walks passed. The catalog uses the earlier synthetic catalog capture; attempts to refresh it under the triage and output-size walks hit a PowerShell timeout during WebView teardown. These are documentation/UI checks against the existing app build, not proof of the new packaging.

The installer switches from a custom NSIS build to Tauri's standard NSIS bundle. Before release, qualify the migration from the actual publicly released v0.3.0 installer, including the current signing identity, exact asset/manifest and checksum, and preservation of a synthetic catalog and archive at default and custom install paths. The standard Tauri candidate was committed as d3f9a9a. [Release dry run 50967670503](https://github.com/echozulucode/projectarium/actions/runs/50967670503) passed the Windows suite and produced the NSIS installer but the rehearsal failed before signing: the released v0.3.0 setup returned exit 2 after the test had already installed and uninstalled v0.3.1 in the same directory. The pinned Tauri NSIS source documents that an in-place _?= uninstall cannot delete its own executable. That leftover is the likely cause; the failed run did not log directory members. The revised rehearsal runs an uninstaller copy outside the installed folder, asserts clean program removal and preserved archive canaries, and starts the pinned old installer in a separate fresh destination. Phase and fixture-member diagnostics now identify any subsequent failure. The PowerShell parser, workspace version check, documentation YAML parse and mock uninstall helper test passed locally. The mock verifies the copied executable, arguments and canary checks without running NSIS. The rehearsal correctly refused to run on an account with v0.3.0 installed. A clean Windows runner must still pass the migration; no new tag or release.

## 0.3.0 dependency review

On December 21, 2026, a separate worktree reproduced the local first-release edits on top of f75984f. The existing release work had already upgraded zip from 4.6.1 to 9.10.0. The additional desktop changes move Tauri to 2.13.1, tauri-build to 2.8.1, rfd to 0.18.0 and the UI API to 2.13.0. The locked Linux tree resolves glib 0.22.11. The release version stays at 0.3.0.

The [provider comparison](research.md#030-provider-comparison-21-december-2026) accounts for all four open dependency alerts. Using the same December 19 feeds, OSV-Scanner 2.8.0 reported six affected Rust packages on the hosted lock, three with the pending changes and one in the candidate. Cargo Audit 0.23.0 reported ten advisory entries, then zero, then zero. Warnings declined from three to one. The UI lock had zero OSV matches at all three stages. These offline checks skipped yanked status.

Windows checks used Rust 1.97.0, Node 24.13.0 and just 1.60.0. `just audit` passed with zero npm vulnerabilities. Cargo Audit 0.22.0 warned about unmaintained chrono 0.4.45 in activity and an advisory for the unrelated registry crate named model. The locked model 0.3.0 is a local workspace package. No advisory suppression was added.

`just check-version 0.3.0`, `just setup`, `just build`, `just test walk`, `just ui-check` and `just archive-check` passed on disposable Windows fixtures. The workspace passed 289 tests and ignored 12. Two new tests check every locked zip and glib version and the JS/Rust Tauri minor pairing. The Node space, continuity and potential suites passed 11 tests. After the separate archive scenario annotations arrived, formatting passed and `just trace` linked three of 277 scenarios to tests. The archive test edits changed only comments.

The combined `just verify` invocation could not replace the running desktop executable during a concurrent archive walk. All constituent recipes passed separately. The remaining native, action, productivity, removal, triage, individual and relink checks passed in sequence. The ignored 1,000-project benchmark also passed when invoked separately.

**[Hosted follow-up at 25c4725](research.md#hosted-checks-on-21-december-2026).** GitHub confirmed all four dependency alerts fixed and zero open code alerts. PA-I75 is resolved. PA-I74 blocks release. Linux failed a shelf listing assertion and Windows failed two archive fixtures with invalid Git indexes. Reproduce each failure and require both jobs to pass on the next candidate. Signing and release stay on hold.

M1–M5, PA-6.1 through PA-6.7, PA-7.1 through PA-7.5, [PA-8.1](#pa-81-cleanup-without-typed-codes) and the [indexing rework](#fast-first-list-and-background-indexing-2026-12-19) are integrated on Windows. Verified ZIP and restore are available for supported projects. See [run instructions](../README.md) and the latest fixture results below. Desktop file quarantine and whole-checkout quarantine each require separate confirmation. CLI and MCP remain read-only. See [PA-7.5](#pa-75-permanent-build-cleanup) and the [productivity review](#productivity-review-for-pa-7).

### PA-I74: Windows Git and portable shelf regressions

GitHub CI run 50932570546 at b284ac5 failed two Windows archive tests and the portable shelf test. In a disposable repo, Git 2.41 printed both benign unborn-branch notices; Git 2.56 printed only the no-default-references notice. The latter reproduced the invalid-index error locally before the fix. The shared check accepts either exact notice form only after validating that the checkout has no commits; a nonzero status, unexpected output, or object/index validation failure still blocks the archive. Both failed tests and all 22 archive tests passed with Git 2.56 after the fix.

The portable shelf failure came from applying host path rules to a Windows source path stored in a receipt. The shelf now derives the display name using that path's separators. The source path and restore behavior are unchanged. Both previously failing Windows cases also passed on Git 2.41. The complete Windows `just test walk` gate passed with Git 2.56, including formatting, Clippy, workspace tests, and the CLI walkthrough. The Linux shelf fixture and the complete portable test selection passed on Ubuntu WSL (Rust 1.97.0, Git 2.34.1). Both hosted jobs still need to pass on the corrected commit before release.

### PA-I74: Linux catalog writer lock

GitHub CI run 50937798289 at 7cd325f passed Windows but failed the portable job before the cache assertions: the first scan immediately after registering its root got a catalog-writer contention error. A parallel Ubuntu WSL run of the indexing tests reproduced the same error in a different fixture. A deterministic Linux test reproduced the mechanism by keeping a duplicate of the lock descriptor open when the writer finished. The writer now explicitly unlocks on scope exit rather than relying on closing the descriptor. Real concurrent writers remain blocked; no retry, sleep, or test serialization was added. The duplicate-descriptor regression and 20 consecutive parallel Linux indexing runs passed. The full portable test selection passed on Ubuntu WSL; formatting, catalog Clippy, all 22 archive tests and all 7 indexing tests passed on Windows with Git 2.56. Hosted CI still needs to pass on the updated revision.

## M1 catalog

### PA-1.1 package check

Windows build 26300, Git 2.41.0.windows.1. cargo test -p discovery --locked --offline passed 8 disposable tests covering nested ignore, linked worktrees, gitlink, bare, README opt-in, malformed markers and NTFS junctions. Git subprocesses poll cancellation between commands. Integrated source hashes passed below.

### PA-1.2 package check

Same Windows host. cargo test -p index --locked --offline passed 7 disposable SQLite tests covering ranked FTS, dates, membership, capped reads, license evidence, cancellation, partial publication, deletion and in-place preserved timestamp edits. cargo test -p catalog passed 2 service tests including a watched rename and edit. CLI and WebView2 parity passed below.

### PA-1.3 package check

Windows native debug Tauri + WebView2 and CLI exercised by node verification/walk.mjs --desktop --native. Native folder selection, Explorer path verification, Forget, matching checkout IDs, license/date filters, ignored overlap, search, detail, inert Markdown, cancel and retry passed. SHA-256 trees including Git metadata unchanged. Offline, rename and add passed via CLI. No installer built or run.

### M1 integrated gate

Offline just setup and just verify exited successfully with Node 24.13, Cargo 1.95 and an AMD Ryzen 7 5800HS. TypeScript and Vite built, Rust formatting and Clippy passed, 18 Rust tests passed plus the separate benchmark. The feature files describe acceptance. Executable checks live under discovery/tests, index/tests, catalog/tests and verification.

The final Windows debug run saw the Cancel control after 3 ms in the WebView DOM. A filtered search returned during refresh. This measures control availability, not time until a Git child exits. The two main roots and ignored overlap visited 45 directories, issued 28 Git commands and read 192 bounded document bytes across three README bodies and license evidence. A separate watched edit reached the published index in 296 ms. Overflow handling was tested by injecting a rescan hint, without inducing a Windows kernel buffer overflow.

| 1,000 synthetic folder projects | Time | Dirs | Git processes | Document bytes | README reads |
| --- | ---: | ---: | ---: | ---: | ---: |
| Cold | 1.777 s | 1,001 | 0 | 33,500 | 1,000 |
| Warm | 1.104 s | 1,001 | 0 | 0 | 0 |
| One edit | 0.999 s | 1,001 | 0 | 34 | 1 |

Local search p95 was 25.94 ms over 100 mixed queries through the Rust service. These results are for disposable local data only. Counters exclude Git's internal file reads. A watch hint schedules reconciliation across configured roots, with a periodic 15-minute fallback. Scan time still scales with directory count and Git processes.

No installer, signed release, Linux run, remote CI, physical drive disconnect, or real-root benchmark was performed. Offline was simulated by moving a disposable root. M1 does not establish removal safety. See PA-I01 and PA-I03 in the issue register.

## M2 evidence and preview

PA-2.1 and PA-2.2 authorized for read-only evidence and preview only. Contract and acceptance features added. No apply gate opened.

### PA-2.1 package check

Windows build 26300, cargo test --locked --offline -p activity passed six disposable tests. Old dirty work retains separate staged, unstaged drift, untracked and ignored badges. Copy dates count only as observations. Tests cover low and active counts, recent local branches on detached HEAD, shallow history, ignored references, folder scope and calendar month clamping. Git evidence uses cached index metadata, never a worktree diff. Automatic review rejected recursive removal of one standalone synthetic Git probe under the OS temporary directory. No project was targeted.

### PA-2.2 package check

Windows build 26300, cargo test --locked --offline -p preview passed seven synthetic real-Git tests. Verified nested negation, personal and info exclusions, collisions, Unicode, missing context, tracked root and descendants, hard links, ignored references, preserved stores, locked files, junctions and denied enumeration. The access-denied test sets and restores a deny entry on one disposable fixture directory. Error paths block the inspection. No filesystem changes during inspection.

### M2 integrated gate

On 2026-12-17 the Windows debug build passed offline `just verify`. TypeScript, Vite, rustfmt and Clippy with warnings denied succeeded. All 35 Rust tests passed plus the separate benchmark. The expanded `verification/walk.mjs --desktop --native` exercised CLI JSON and actual Tauri WebView2 controls, including a three-month assessment, rating filter, tracked artifact blocker, cross-root Squeaky Clean batch, protected local data and reference clone, Explorer and folder picker. Source fixture SHA-256 digests including Git metadata matched before and after.

Two catalog integration tests confirmed that changing the staged index changes the snapshot ID without modifying an earlier report, an index lock blocks inspection, unknown IDs are rejected and newly ignored or replaced checkouts fail closed. The Git adapter accepts fixed evidence commands and limits output. The 1,000-folder regression benchmark measured 1.176 s cold, 0.972 s warm (zero README bodies), 0.898 s after one edit and 21.92 ms local search p95. These timings measure the catalog, not on-demand evidence traversal.

No installer, release build, remote CI, Linux execution, real-root scan, hung subprocess tree or 15-minute real-time UI expiry test was run. Snapshot expiry fields were tested. The evidence is bounded and non-atomic. Local context markers cannot prove ownership, and the inspection does not fully characterize alternate data streams, every possible cache configuration or file sharing. At the M2 gate, no write interface was enabled.

## M3 kickoff

The user authorized PA-3.1 and PA-3.2 with fixture-only mutation tests. M2 provenance and Windows access tests passed. Its reports remain observational. New gates require live Windows handle validation, same-volume quarantine, item-specific confirmation, drift refusal and receipts before widening coverage to ignored files.

### PA-3.1 gate

Windows 10.0.26300 fixed NTFS, disposable TempDir and WebView2 fixtures only. cargo test --locked --offline -p catalog --lib --test evidence passed 17 tests including six handle-level and four artifact-policy tests. New file, newly tracked file, late Git boundary, wrong phrase, replay, destination collision and exact identity-preserving move exercised. just action-check passed actual desktop selection, rejected wrong phrase, quarantine receipt and preservation of a personal file. A directory notification race initially dismissed the UI preview. Retest passed after restricting generated directory-only hints. just dev launched Tauri against Vite on loopback and showed the empty library using an isolated catalog. Gate opens PA-3.2 only.

### PA-3.2 gate

Disposable Windows Git tests passed for root and nested rule provenance, staged deletion, negation, global and personal excludes, sensitive paths, reference work, drift before apply and partial completion after late drift. The first combined WebView2 run lost a preview on an ordinary directory timestamp hint while inspecting a reference clone. After the watcher fix, just action-check passed both desktop modes. No real project was used for action tests.

### M3 integrated gate

Windows 10.0.26300, fixed local NTFS, 2026-12-17. Offline `just verify` exited 0. TypeScript, Vite, rustfmt, Clippy with warnings denied, 57 Rust tests and the separate benchmark passed. Actual debug WebView2 and CLI agreed on checkout IDs. The native walkthrough exercised both side panels, all three tile sizes, search and filters, Explorer, picker, cancel and retry, assessment, preview and unchanged source hashes. Refresh to Cancel control took 5 ms. A separate visual review used a synthetic 15-project grid. Both native quarantine flows checked initial empty selection, wrong phrase rejection, explicit confirmation, receipt and preserved personal and reference data.

On 1,000 disposable README folders each pass visited 1,001 directories with zero Git calls. Cold took 1.229 s for 1,000 reads and 33,500 bytes. Warm took 1.019 s with no document reads. One edit took 924 ms for one read and 34 bytes. Across 100 local queries p95 was 21 ms.

No installer, release build, remote CI, Linux, removable or cross-volume hardware, real-root actions or end-to-end crash recovery were tested. The review deadline was tested in Rust. Races across the entire tree remain possible. Quarantine retains disk usage and requires manual recovery. PA-4.1 was subsequently approved.

## M4 kickoff

PA-4.1 authorized after Windows M3 verification. Tested scope remains disposable fixtures only.

### PA-4.1 and M4 integrated gate

On 2026-12-17, Windows 10.0.26300, fixed NTFS, offline `just verify` exited 0. Frontend build, rustfmt, Clippy, 75 Rust tests and the separate benchmark passed. Real Git and standalone folder fixtures were disposable. No operations ran on real projects. The Windows debug WebView2 walkthrough covered direct native folder selection, default Git-only behavior, editing root settings, Explorer, CLI parity, read-only previews, quarantine, explicitly omitting one build file from an archive, an unfinished staging warning beside a completed receipt, archive history and confirmed restore. Source hashes matched. An earlier walkthrough used an outdated frontend while the warning was being implemented. The complete rebuild passed.

Service tests compared every retained byte including Git metadata, ignored binary, staged, unstaged and untracked files, preserved empty directories and repeated restore after reopening without roots. Refused corrupt ZIPs, unsafe paths, collisions, forged omissions, drift before and after packing, linked paths and unsupported Git states. Cancellation and a synthetic storage-full writer were exercised. The codec passed a forced ZIP64 member round trip and a real 65,536-directory ZIP64 layout check. A separate temporary WebView2 run used Python zipfile to validate CRCs and independently match all file digests in a 50-member fixture manifest.

The 1,000-folder benchmark visited 1,001 directories and used no Git calls per pass. Cold took 1.251 s for 1,000 README reads and 33,500 bytes. Warm took 971 ms with zero reads. One edit took 945 ms for one read and 34 bytes. Query p95 was 23.63 ms over 100 queries.

Compiled 159 Gherkin scenarios and outlines into 191 cases across 27 files. This checks syntax only. No physical disk exhaustion, process kill, file over 4 GiB, release build, Windows installer, Linux or remote CI verification. Interrupted state was simulated. Private local storage is trusted. Checksums cover bytes, not permissions or timestamps. Historical object path hints can miss LFS dependencies. See PA-I08. Do not infer permission to remove the original. Any M5 work requires a separate decision.

## Catalog review follow-up

Investigate selection flicker, replace desktop commit-range controls with batch activity review, enforce an optional keep marker, and plan automation and Windows exclusions. No expansion of write capabilities.

### Follow-up verification on 2026-12-18

Windows debug, synthetic local NTFS and real Git fixtures. Offline just test passed TypeScript, Vite, formatting, Clippy and 77 Rust tests. The active desktop held the normal executable open during just ui-check. The native, actions and archive walkthroughs passed using copies of the just-compiled desktop and CLI binaries and the same walkthrough with only its executable location changed. The existing desktop stayed open. No installer or release build was run.

Five project switches kept the inspector mounted at a constant grid width. Batch checks covered three projects, found the old folder and exposed possible local changes separately. Search, native picker, Explorer, cancellation, CLI parity and unchanged source hashes passed. Both quarantine flows required deliberate confirmation. New marker tests verified an ignored subtree veto and a parent marker appearing after confirmation. Native ZIP and restore passed. No project removal or permanent deletion is enabled.

The next package covers Windows exclusions, related checkouts and scoped automation.

## PA-4.2 kickoff
Windows exclusions, related checkout notices and local read-only automation approved. Disposable fixtures only. Permanent deletion remains disabled.

### Package checks on 2026-12-18

Windows debug, isolated build, disposable local projects only. Real Git tests cover canonical origin forms, remotes, ambiguous config, stashes, detached history and local refs. Windows policy tests cover aliases and ancestry with synthetic known folders and service checks against pre-existing rows. Package-store protection now reports a blocked directory before traversal on Windows. No system or real project scan was used.

Read-only CLI and stdio MCP subprocess tests cover scoped results, redaction, rejected operations and archive summary. CLI receipt checks include corruption. No external MCP host or installer was tested. See [rules and limitations](detections.md) and [command examples](../README.md).

### PA-4.2 integration gate

Offline `just verify` passed on Windows with TypeScript, Vite, formatting, Clippy, 88 Rust tests and the separate 1,000-project benchmark. Cold 1.170 s, 33,500 bytes and 1,000 README reads. Warm 0.958 s and zero reads. One edit 0.983 s, 34 bytes and one read. Search p95 was 30.7 ms over 100 queries. These folder fixtures do not measure Git enrichment throughput.

Native WebView2 and CLI walkthroughs passed search while scanning, cancellation, retry, unchanged source hashes, stable inspector, Explorer and picker. Five matching checkouts showed one with possible changes, with a sixth no-remote project. Dismissing either review produced no operation. Both quarantine modes, ZIP omissions, history and confirmed restore passed separately. The four Gherkin files specify behavior. They were not executed by a Gherkin runner.

Next gate is review of observation quality and coverage on larger synthetic Git sets. Keep permanent deletion disabled.

## PA-4.3 kickoff

Large Git fixture gate, ranked observations and selection for reviewed actions. Existing IDs and action interfaces remain frozen.

### PA-4.3 Git accuracy and selection contracts

The first Windows run of the ignored git_scale test passed while the workspace compiled. The 105 real Git fixtures formed 20 groups of five plus five without remotes. Each group contained a clean synced copy, staged work, unstaged work with a stash, untracked work and a local commit beyond the tracking ref. Every expected flag, upstream count and identity matched. The 3,255 SHA-256 hashes include Git internals and account for the deliberate README edit.

Cold, warm and edited scans took 15.60, 23.37 and 15.81 seconds with 105, zero and one README reads respectively. Each used 210 Git calls. Three workers observed all copies in 46.79 seconds. Concurrent search p95 was 13.28 ms over 426 queries. These are observations under load, without a performance threshold.

Queue component type checking and the independent native test syntax check passed. UI behavior is covered by the integrated checks below.

### PA-4.3 Windows walkthroughs

Offline `just verify` passed 88 Rust tests, formatting, Clippy, frontend checks, the existing 1,000-folder benchmark and native Windows regressions including both confirmation flows, ZIP restore and CLI parity. The native 36-project scale test with a disposable catalog completed automatic observations 20.16 seconds after launch, including 14.10 seconds of enrichment. During checks the three WebView2 searches displayed results in 122, 106 and 60 ms. These are individual measurements, not a latency guarantee.

Selection stayed fixed while matches arrived. The priority order and count sort, two cleanup groups, clearing on filter change, exact pair review, one verified ZIP, a skipped second project and unchanged source hashes passed. The Gherkin scenarios are acceptance documentation. No Gherkin runner, Windows installer or release build was run. No real catalog was tested.

The `just git-scale` repeat after compilation passed on disposable projects outside the checkout. Cold 12.38 s, warm 11.76 s, one edit 12.01 s. All three scans made 210 Git calls, reading 105, zero and one README. Observations took 34.40 s. For 320 concurrent full-result searches, p95 was 9.41 ms. The same ground truth and source hash checks passed. Further profiling of Git startup is tracked in PA-I12.

### Right-pane verification

Final workspace build on Windows passed `just desktop-scale`. The right pane kept details visible while collapsing ranked observations. The 36-project run took 19.27 seconds from launch to full coverage, including 12.35 seconds of enrichment. Three searches during checks displayed results in 109, 95 and 44 ms. Hidden unchecked rows left the selection. Newly observed matches stayed unselected. The cleanup and archive queue checks and source hashes passed again. The six-project comparison walkthrough also passed with a synthetic screenshot and masked fixture path.

## PA-4.4 kickoff

Discovery owns discovery/src/lib.rs and discovery/tests. Observation owner controls activity and discovery/src/git_signals.rs. Storage owns catalog/src/archive.rs and catalog/tests/archive.rs. Lead owns integration, UI, benchmark and documentation. Public APIs remain compatible.

### PA-4.4 package checks on Windows

Disposable fixtures and offline builds only. Discovery passed 15 tests covering warm reuse, changed and missing objects, unborn branches, worktrees and packed refs. The process holds up to 8,192 verified repository and commit timestamp pairs. Activity and Git-signal tests passed. The isolated call comparison dropped from nine calls to six without tracking refs and seven with them, excluding catalog guards. The 105-checkout benchmark under build load retained every expected flag and all 3,255 file hashes. Warm discovery used 105 Git calls and zero README reads.

Archive storage passed 10 tests including legacy and current receipts, duplicates, replaced storage, junctions, verification and restore. Native settings checks passed for invalid input, cancel, save, restart, all projects visible, and no archive directory created by a read-only review.

### PA-4.4 integration on 2026-12-18

Offline `just verify` passed TypeScript, Vite, formatting, Clippy, 95 Rust tests and the separate 1,000-folder benchmark. The WebView2 and CLI fixture checks covered the older filter, all-project default, cancellation, Inspector stability, native picker, confirmation, quarantine, ZIP verification, restore and source preservation. No Windows installer or release build was run.

`just scale` passed. The 36-repository native walkthrough displayed three searches during enrichment in 114, 140 and 48 ms. Enrichment took 7.09 s, compared with 12.35 s in PA-4.3. Launch to full coverage was 14.05 s. The queue created one verified archive under Archives and skipped the next with all source hashes unchanged.

The 105-checkout portion overlapped the end of the regression walkthroughs. It took 14.89 s cold, 7.32 s warm, 6.43 s after one edit and 22.11 s for observations. All 20 same-origin groups, the five unconnected projects and all 3,255 hashes matched. Timings vary with system load.

Standalone `just git-scale` repeat after builds and walkthroughs finished, Windows debug, Git 2.41.0.windows.1, 105 synthetic repositories

| Measurement | PA-4.3 | PA-4.4 |
| --- | --- | --- |
| Cold scan | 12.38 s | 12.69 s |
| Warm scan | 11.76 s | 5.87 s |
| One README edited | 12.01 s | 5.97 s |
| Three-worker observation pass | 34.40 s | 21.48 s |
| Concurrent search p95 | 9.41 ms | 7.95 ms |

Cold discovery used 210 Git calls. Both warm and edited discovery used 105. README reads were 105, zero and one. Observations used 980 calls including boundary checks. All 202 searches returned 105 results and the same ground truth and hashes passed. These are individual measurements. The improvement applies to repeat scans in one process. Cold scan time did not improve.

## PA-5.1 kickoff

Recoverable duplicate-checkout review authorized. Windows tests use disposable fixtures only. No permanent deletion. See the contract and removal scenarios.

## PA-5.1 Recoverable checkout removal

[Acceptance scenarios](../features/removal.feature) · [User and recovery guide](../README.md#your-data)

- Git evidence requires an independent survivor. Every source object must be reachable from the survivor's own branches or tags. History fixtures rejected stash, detached HEAD, ignored and staged changes, tracking-only tips, unreachable objects and different commits with the same tree. A local throwaway bare repository seeded the independent clones. No transport or remote verification during review.
- Windows quarantine uses one non-replacing directory rename. Protection includes configured roots, a subtree marker veto, an authenticated recovery journal, an intact catalog key and pinned backup files. A final membership check supplements content hashes. A directory handle alone cannot stop child writes. Quarantine keeps the bytes on disk.
- The desktop requires an explicit survivor and a one-use typed phrase valid for five minutes. The complete matching ZIP must pass fresh test extraction. A separate history confirmation returns the folder to a vacant original path. The first immediate recovery encountered a watcher lock. PA-I13 records the bounded lock wait and successful retest.
- Windows disposable fixtures only. cargo test --offline --locked -p catalog --test removal passed all 10 integration tests in 41.03 s including catalog reopen, approval replay, key replacement, tampered receipt, altered quarantine contents, corrupted ZIP, root and survivor drift and occupied recovery destination. Original hashes and directory identity were preserved after recovery. Gherkin defines expectations. Rust and the desktop walkthrough provide executable coverage.

Windows 11 build 26300, offline just verify passed. The workspace run passed 116 Rust tests before the final key guard and added regression, followed by the 10-test focused run above. Formatting and workspace Clippy with warnings denied passed again. The desktop rebuilt with the guard. Actual WebView2 and CLI verified full ZIP creation, explicit survivor selection, wrong phrase disabled, quarantine, immediate history recovery and exact tree hashes and IDs. Native picker, Explorer, cleanup, archive restore, observations and settings restart also passed. The 1,000-folder benchmark read 1,000 / 0 / 1 READMEs in 1.453 / 1.086 / 1.167 seconds for cold / warm / edited scans. Local query p95 was 43.44 ms across 100 searches.

Limits include trusted local catalog storage, exclusive use during a move and the archive limits in PA-I08. No live roots, external remote, second physical volume, process kill, Linux, installer, upgrade, signing or release verification. No purge or automatic expiry of quarantined data. The next gate is PA-5.2 Windows packaging and upgrade recovery, including key and journal persistence.

## PA-5.2 kickoff

Windows installer, installed preview and recovery across a version change. Use disposable fixtures only. See the contract.

## PA-5.2 Windows installer and recovery

Windows 11 build 26300, x64 MSVC release builds, NSIS 3.13. [Setup and recovery instructions](../README.md#install). The baseline is synthetic. Both versions use this source and the same catalog schema. All test installs, browser profiles, catalogs and project inputs were disposable.

- Offline just test passed formatting, workspace Clippy and 118 Rust tests. All 11 checkout integration tests passed, including independent ZIP restore when the original key is missing and successful recovery when it returns.
- The NSIS installer and uninstaller checks passed for a Unicode path with spaces, both binary hashes, occupied and unrelated targets, junction ancestor, altered executable, both executable locks, unknown files, upgrade, downgrade refusal and preservation of unrelated data during uninstall. The English native wizard installed both matching binaries in a separately verified disposable destination.
- Installed desktop and CLI passed preview, saved preferences, full archive, explicit quarantine and app shutdown on 0.1.0. Upgrade to 0.2.0 retained the configuration, original key, checkout receipt, archive receipt, manifest, ZIP and both checkout trees. Actual WebView2 settings, a separate ZIP restore, explicit original recovery and CLI IDs passed. Source tree hashes matched after recovery.
- No signing, release publication, real user catalog, default profile install, physical power interruption, Linux test or historical schema migration. The installer is file-only. It leaves registry, shortcuts and automatic updates out of scope. PA-I15 tracks remaining distribution work.

Final just installer-check passed end to end with Cargo offline. The entire closed catalog tree matched immediately before and after setup, before the candidate first opened it. The unsigned 0.2.0 x64 installer was 3,547,515 bytes. SHA-256 for this run was 3778da57608033011fce32b5b62669c9baed49aa7efee475e3c64f86564356b0. Rebuilds can have different checksums.

## PA-5.3 kickoff

The original PA-5.2 setup checksum matches the recorded result. SignTool is installed. No usable Windows code-signing certificate or local Windows Sandbox executable was detected.

## PA-5.3 Release hardening

**Local checks passed. Distribution remains blocked on PA-I15.** Windows 11 build 26300, x64 MSVC, Git 2.41.0.windows.1, NSIS 3.13. Only disposable data and installations were exercised. See [release checks](development.md#qualify-a-windows-candidate).

- Cargo offline just test passed formatting, Clippy and 118 Rust tests. Just release-check passed against the retained 0.2.0 installer identified above. Both WebView2 and CLI verified intact preferences, library IDs, key, receipts, quarantine and original file hashes, a separate ZIP restore and confirmed checkout recovery. The native wizard passed. The separate installer.mjs run also passed lock, replacement, unrelated data and uninstall checks.
- Test-only setup processes exited abruptly during backup, publication and pre-cleanup. Each partial folder survived retry and uninstall refusal unchanged. A fresh directory worked in all cases. The mid-publication case also exercised recovery through the installed UI with real disposable Git clones. No physical power cut or filesystem fault was simulated.
- All nine signing refusal fixtures passed. Missing configuration stopped the signed build. The real unsigned setup was rejected, and a verification-only NSIS hook refused an unsigned uninstaller. No actual publisher signature, trusted timestamp service, trust-store modification or publication. The positive signing path remains unverified.
- Fresh isolated first launch on this development host passed with PowerShell 7.7 and again from the extracted kit with Windows PowerShell 5.1. Windows Sandbox and a clean Windows VM were unavailable. No claim of clean-machine compatibility. No real projects or permanent deletion.
- Recorded unsigned 0.2.1 setup SHA-256 a89c5032c1fdf11f35ea0ba241f4fb5c4d5e5b20d8c316466699c93dd9d58a55. Windows-check ZIP SHA-256 01e51a3e0dc2738f040405097fe55e305071e5fbcd5c82616beade0743ddf6dd. Rebuilds can differ.

## PA-6.1 kickoff

Improve library navigation, age and duplicate comparison with current evidence. Verify with disposable Git projects and the native UI. Signing deferred.

## PA-6.1 Older projects and duplicates

The development desktop now has sidebar views with live counts. [Older projects and Duplicates](../README.md#use-it) use existing background observations. The right pane retains the ranked observations. Group selection, individual checkboxes and Select all use the existing bounded cleanup and individual archive reviews. No new filesystem commands. Permanent deletion stays disabled.

Windows 11 build 26300, disposable fixtures only. TypeScript and Vite built successfully. Just triage-check passed five deterministic checks and a native WebView2 walkthrough at 1220 and 940 pixels wide. Nine Git projects across two roots included seven related checkouts in two groups, one changed copy, a singleton and one without a remote. Four dated dormant projects sorted by the later write or commit. Three older duplicate members remained in two groups. A two-member group entered cleanup review and the archive queue. Dismissing both left the trees unchanged. The extended node verification/walk.mjs --triage run also verified root and search scoping, deselection, grid and older-list comparison shortcuts, and unchanged source hashes.

Just native-check observations-check desktop-scale passed with the actual CLI and desktop. The settings restart, native picker, Explorer, five-copy observation, search, cancellation and stable details panel checks passed. A separate 36-project run completed background checks in 7.85 s after checking started. Three searches displayed results in 116, 140 and 47 ms during checks. The walkthrough verified bounded selection, two cleanup reviews, one verified archive and one skipped archive. All fixture source hashes matched. These are single-run observations.

Signing remains deferred. The previous unsigned installer predates this UI. No installer rebuild, full Rust suite or clean VM run in PA-6.1. The next usability decision is whether to add user-marked keepers that persist across reviews. No keeper was inferred or marked automatically.

## PA-6.2 kickoff

Verify keeper persistence, incomplete Git histories, optional folder detection and honest storage feedback. The requested real-directory review is limited to read-only metadata. No real paths enter documentation or tests.

## PA-6.2 Keepers and archive candidates

Windows 11 build 26300. All tests used disposable fixtures. A separate requested read-only directory review used names and metadata only. No automated test or operation targeted the directory.

- Keeper preferences survive restart, veto a conflicting survivor and block an already reviewed retirement of the keeper. Missing or altered records fail closed. Preserve the private Keepers directory and key. Losing the whole directory looks like first use. No project-side marker is created.
- The older filter admits dated review candidates including uncommitted drafts. Folder estimates remain limited. Full ZIP and separate restore passed for new repositories with no index and no objects. Missing indexes with commits or orphaned objects were refused. Folder conventions are opt-in and shallow except for README.md.
- Immediate receipts show retained or added bytes with Windows free-space samples. Other drive activity affects the delta. No permanent deletion.
- TypeScript, Vite, rustfmt, workspace Clippy and 131 Rust tests passed. Discovery was rerun after adding cancellation during marker inspection. Seven triage and three receipt checks passed. Just benchmark measured 1,000 synthetic folders in 1.30 s cold, 1.00 s warm and 0.95 s with one edit. README reads were 1,000, zero and one. Query p95 was 31.77 ms for 100 queries.
- A running development app locked the default Windows executable during just verify after the Rust tests. Left the app running. Used the newly linked desktop and CLI in a separate binary directory through PA_FIXTURE_BIN. Setting CARGO_TARGET_DIR in the tested app correctly blocked artifact cleanup on the first attempt. Repeated with only the binary location redirected.
- Native verification/walk.mjs runs passed for --keepers, --triage, --actions, --archive, --observations, --removal and --desktop --native. The picker, Explorer, cancellation, retry, offline root and incremental refresh passed. Verified star, restart, replacement, clearance, group exclusion, both draft age labels, three standalone CLI additions, 940 and 1220 pixel layouts, live drive readings, explicit confirmations, checkout recovery and fixture hashes.

Signing remains paused. No installer build, upgrade or clean VM test in this package. Consider explicit inclusion for mixed-media folders as the next scope decision.

## PA-6.3 Individual folder projects

**Add project** and the CLI add-project command persist an exact non-Git folder in the catalog. Existing roots default to recursive discovery. Forget removes a membership. The same path cannot change scope implicitly. Artwork and document dates are limited evidence. Archive review remains available for supported folders. No file cleanup, checkout retirement or permanent deletion for individual folders.

Windows 11 build 26300, disposable fixtures only. Native WebView2 and the Windows picker added a markerless folder with Unicode and spaces. Verified matching CLI identity, name search, child project isolation, artwork age, separate full ZIP restore, restart, catalog-only forgetting and unchanged SHA-256. The first automation run looked for the sidebar in an empty library. Corrected the walkthrough to use the welcome action and check the sidebar once populated.

Seven catalog tests cover overlapping membership in both forget orders, legacy settings, offline and replaced identities, Git boundaries, protected paths, archive and cleanup exclusion. A separate scoped MCP integration test passed for a parent root that independently discovers a child. MCP remains read-only. No installer, upgrade, signing or clean-machine run in this package.

`just verify` passed with 141 Rust tests, ten frontend checks, formatting, Clippy, TypeScript, Vite, all native walkthroughs and the benchmark. The added MCP scope case then brought the distinct Rust count to 142 across runs. All four CLI automation tests and final workspace formatting and Clippy passed. For 1,000 disposable folders the benchmark took 1.18 s cold, 1.05 s warm and 0.93 s after one edit. README reads were 1,000, zero and one respectively. Query p95 was 30.02 ms. Next decision is whether to support explicit relinking of moved individual folders. Automatic adoption of replacements remains blocked.

## PA-6.4 Relink and cleanup review

Windows 11 build 26300, disposable fixtures only. Relink uses a five-minute, one-use review bound to the old registration and original folder identity. The native picker verified cancel, confirmation, restart, stable CLI identity and unchanged source hashes. Rust tests rejected copies, moved targets replaced during review, new Git boundaries, symlinks, expired approvals and repeated use.

Ordinary cleanup permits verified artifacts in a strictly checked initial repository. Squeaky Clean still requires a saved baseline. Whole dependency folders require local ignore evidence, manager layout checks and a fresh member inventory. Review is unchecked by default. The native npm walkthrough verified the warning, one folder selection, confirmation, intact quarantined file contents, untouched draft and collapsed success details. Rust fixtures covered both managers, same-size rewrites, added members, locks, tracking, keep markers and NTFS restrictions. Concurrent writers remain a risk. Supported layouts are deliberately narrow.

`just verify` completed TypeScript, Vite, formatting, Clippy and 154 Rust tests before Windows refused to replace the running development executable. Left that session open. Built isolated binaries using CARGO_BUILD_TARGET_DIR and PA_FIXTURE_BIN. `just relink-check` passed. The remaining WebView2 and CLI walks passed individually for native picker and Explorer, both cleanup modes, archive and restore, observations, checkout removal and recovery, triage, keepers and individual projects. All ten frontend tests passed. `just benchmark` measured 1,000 disposable folders in 1.41 s cold, 1.21 s warm and 1.14 s with one edit. README reads were 1,000, zero and one. Query p95 was 35.70 ms during the separate build.

No installer, upgrade, clean-machine or signing checks in this package. No real-root tests or permanent deletion. Next decision is whether to expand manager-specific verification for more complex dependency layouts.

## PA-6.5 Folder cleanup and navigation

Windows desktop review groups supported Cargo, npm and Python layouts. Squeaky Clean shows repository-ignored folders separately and preserves mixed or unknown contents. Selected folders require typed confirmation, a new inventory, identity checks and matching hashes. Moves remain recoverable on the same NTFS volume. CLI and MCP stay read-only. Signing remains on hold.

Right-click or press Shift+F10 on a location or project. Explorer navigation rechecks the saved ID. A native WebView2 run verified project and root paths, focus, keyboard dismissal and both Explorer launches. A WebView-only clipboard substitute checked exact strings without reading or overwriting the Windows clipboard. Rust rejected a replaced root.

Disposable evidence includes an offline synthetic Cargo crate built through failure, debug and release, internal and external hard links, mixed ignored output, same-size edits and a 5,001-file dependency tree with a protected member. A native CPython 3.13 environment created without pip moved as a single choice with a collapsed receipt and matching hashes. Installed Python packages and npm shims used synthetic metadata. No network installs or user-project tests.

`just verify` passed on Windows build 26300 with Git 2.41.0.windows.1, offline builds and isolated binaries using CARGO_BUILD_TARGET_DIR and PA_FIXTURE_BIN. The run covered 162 Rust tests plus the benchmark, ten frontend tests, formatting, Clippy, CLI, WebView2, Explorer, archive, restore, checkout recovery and relinking. Offline menu and duplicate batch-selection checks passed. The interrupted Rust target without its empty build lock and a nested scoped npm installation each produced one unchecked choice and one receipt entry. Quarantine hashes matched. The 1,000-project benchmark measured 1.41 s cold, 1.23 s warm and 1.30 s after one edit. README reads were 1,000, zero and one. Query p95 was 41.25 ms.

Two additional preview regressions passed in the nine-test real Git suite. After the full run began, the lead extended shared Cargo folder protection and added post-hash checks for Git, manager configuration, ignore rules and keep markers. Workspace Clippy and 50 catalog unit tests plus 16 evidence tests passed after the final changes. A new marker introduced after hashing vetoed the move.

The rebuilt desktop passed `just python-check relink-check` for Python, relinking, scoped npm and interrupted Cargo. An earlier rerun timed out before the Python review opened during startup. The fixture now waits for background coverage before opening review. No action had started at the timeout.

No real project operations, permanent deletion, signing, installer, upgrade or clean-machine checks in this package. Stop active writers before moving folders. Concurrent changes remain possible between checks and rename. Next gate is wider fixture coverage of package versions and custom build outputs.

## PA-6.6 Routine build cleanup

The desktop shows output, path, size and the quarantine effect in a compact review. Warnings surface abnormal conditions. Details holds Git evidence, exclusions, destination and expiry. A brief result opens into receipt and space readings. Typed confirmation, fresh revalidation and same-volume quarantine remain required. Permanent deletion stays disabled.

Expanded [manager checks](detections.md#dependency-folder-cleanup) cover typed and dual-format npm routes, Python stubs, console scripts, optimized caches and platform-specific extensions, plus Cargo checks, tests, examples and benchmarks. Unknown files, unsupported layouts, invalid digests and unverified aliases still block the folder. Full archive and ordinary cleanup support verified initial Git branches with staged work. Tests preserved both the staged and working versions of a draft through archive and restore. The separate Squeaky Clean action still requires a local commit.

Windows build 26300, disposable fixtures only. Workspace Clippy with warnings denied, formatting, frontend production build and 142 tests from `cargo test --locked -p catalog -p discovery -p preview` passed. Two scale benchmarks were skipped. Native WebView2 runs exercised the Python, npm and Cargo workflows, both confirmation modes, protected mixed output, relinking, triage and verified ZIP restore. npm and installed wheel contents were synthetic. CPython generated a real environment without pip. Offline Cargo compiled disposable fixtures without launching their binaries. No installs, signing, upgrade or clean-machine tests.

A fixture teardown encountered a locked WebView profile after the assertions passed. The host rejected a manual recursive removal attempt. The test harness now requests normal app closure and retries were successful. One temporary browser cache remained outside project roots. Next gate is compatibility fixtures for additional package versions and independently verified manager outputs. Concurrent writers and unsupported repositories remain limitations.

## PA-6.7 Recommended cleanup

Review cleanup opens verified build items directly. They start checked. Move to quarantine confirms the current selection in one step for a clear ordinary draft. The Rust engine rejects empty, duplicate, foreign, expired or reused approvals. Warnings, exclusions and Squeaky Clean keep typed review. Ignored scratch files require manual selection. The separate archive and checkout actions are unchanged.

Windows build 26300, isolated binaries and disposable fixtures only. Added [layout coverage](detections.md#dependency-folder-cleanup) for npm v2 project locks and CommonJS resolution, Windows stable-ABI Python wheels and strong RECORD hashes, and explicit Windows x64 MSVC workspace builds with library outputs. Installed dependencies were synthetic, CPython generated a temporary environment without pip and offline Cargo compiled synthetic crates. No package installs or fixture binaries launched.

Workspace Clippy, formatting, frontend build and ten frontend tests passed. The locked workspace suite passed 179 tests with three scale tests ignored. One additional real Git test passed separately. A same-size npm lock edit prevented either folder in a recommended batch from moving. A fresh draft moved both. WebView2 verified preselection, clearing an item, one confirmation, hash-matched quarantine and receipt, mixed output, typed Squeaky Clean, batch scope, CLI parity, triage and observations. The two-item npm v2 and Cargo walk is in `just action-check`. The first native attempt waited for a retired mode chooser. The updated walkthroughs passed against the direct review.

No installer, signing, upgrade, scale or clean-machine runs in this package. Permanent deletion stays disabled. Local evidence cannot guarantee dependencies were never edited. Stop active writers before moving output. Next gate is independent evidence for additional package graphs and target platforms.

## Productivity review for PA-7

Reviewed all 27 feature files on Windows. The [prioritized plan](plan.md#productivity-priorities) puts finding the right project first, then storage decisions, selection continuity and recovery. PA-I26 through PA-I29 are open. The 15 scenarios tagged `@planned` describe proposed work. PA-6.7 remains the latest implementation.

The official Gherkin parser and compiler accepted 152 scenarios and outlines expanding to 184 cases. Checked step order, outline columns, package tags and plan links to features. This was a specification review only. No desktop walkthrough, application tests or installer checks ran. Next gate is PA-7.1 with a disposable five-copy comparison and empty-result recovery.

## PA-7.1 Find the right copy

Windows build 26300, disposable roots and isolated catalog only. `just productivity-check` built the UI, CLI and desktop and passed the WebView2, native picker and Explorer walkthroughs. PA-I26 is resolved.

- Five copies across two roots, one edited and another designated keeper. Following the notice focused the edited copy with dates, paths and keeper visible and no batch selection. Cleanup and archive opened for review and were dismissed. The scripted path to the edited copy went from two actions to one. The baseline took 16 ms and the final run took 20 ms on equivalent synthetic catalogs. Automation timing includes polling and assertions. No speedup or human task time is established.
- Keyboard activation of Clear age filter preserved the query and root. An offline root offered Retry. A completed empty scan opened Add project at the validated root. Cancel left the catalog unchanged and a second attempt added only the chosen child. Fixed a stale root selection during startup refresh.
- A unique local commit blocked removal. Explorer opened the original from the warning and the comparison remained available. CLI identities and fixture hashes matched. No permanent deletion.
- Thirty Rust tests passed across catalog redundancy, removal, individual folders and replaced-root Explorer checks. Formatting and desktop/catalog Clippy passed. Gherkin parsed 153 scenarios and outlines into 185 cases across 27 files. Eleven scenarios remain planned.

No full workspace suite, installer, upgrade or signing run. Other tasks were checked for functional outcomes without paired timing baselines. Next is PA-7.2 for output size and disk impact before approval.

## PA-7.2 Output sizes and storage impact

Windows build 26300, disposable fixtures and isolated catalogs only. PA-I27 is resolved. [Desktop instructions](../README.md) and [contract](contract.md#pa-72--output-sizes-and-storage-impact).

- `just output-check` built the desktop and CLI and exercised the Windows WebView. Cancel and retry ranked three older results in one action after filtering, with a recent larger project outside the scope. The final measurement took 499 ms including UI polling. The 4 MiB and 800 KiB outputs preceded an unknown size. No projects were checked by ranking. No comparable pre-change size sort existed. The smaller fixture exercises ordering without benchmarking multi-gigabyte builds.
- Tracked output remained protected. The first Explorer test exposed an incorrect discovery exclusion. The corrected content rules passed native navigation to the containing folder and rejected replacement in Rust. Archive review showed the destination, retained original and extra space requirement. The read-only walkthrough preserved source hashes.
- The two-folder ordinary review stayed under 400 pixels tall and showed the quarantine destination and zero expected savings. A timestamp change prevented a move. One recheck retained the explicit Cargo opt-out and identified changed npm output. A fresh confirmation moved only the dependency folder with matching hashes.
- The native actions and triage walkthroughs passed including typed scratch confirmation and 940 and 1220 pixel layouts. Rust suites passed 10 preview real-Git tests and 21 catalog evidence tests. All ten frontend space and triage tests passed. Formatting, workspace Clippy and Gherkin parsing passed (154 scenarios and outlines, 186 expanded cases). Six scenarios remain planned.

Apparent sizes count paths, including protected work. Physical allocation and actual savings can differ. No full workspace test suite, scale benchmark, installer, upgrade or signing run. PA-7.3 is next for selection continuity.

## PA-7.3 Selection continuity

Windows build 26300, isolated catalog and disposable local Git projects only. PA-I28 resolved. See [selection behavior](../README.md) and [the contract](contract.md#pa-73--selection-continuity).

- A watcher refresh removed two matches and added one. The remaining 33 stayed checked. Search, Older and the inspected row were retained at the same vertical offset. Restoring the missing projects left them unchecked. The initial scroll test caught a jump when focus changed. Restoring position only on order changes fixed it.
- From a single selection of 35 projects, one review and explicit move covered the first 32. The receipt offered the remaining three. Space activated the next review without moving anything. A second confirmation moved only the remaining folders. Two receipts covered 35 distinct projects, all moved folders were present in quarantine, the extra project stayed untouched and source and Git hashes matched.
- A separate three-location run restored only the disconnected root. Both other generations and selections stayed intact. An unrelated change invalidated an open approval. A regression exposed an old activity report after changing the age window. The inspector now waits for current evidence and the desktop rerun passed.
- Five catalog service tests and 13 frontend tests passed, including partial receipt and selection identity cases. Desktop and CLI parity, cancellation and retry, triage at 940 and 1220 pixels, keeper persistence and changed build recheck passed. Formatting, workspace Clippy, document validation and Gherkin parsing passed (157 scenarios and outlines, 189 expanded cases). Partial and declined group outcomes have unit coverage only.

Final `just continuity-check` passed. The scripted refresh took 12.4 seconds through completed observations. The two reviews and moves took 148.7 seconds from first review to final receipt on the debug build, including waiting and polling. These were small Cargo output fixtures with empty build locks. No paired baseline or throughput claim. The benefit measured was zero repeat selections and two separate approvals. No full workspace suite, installer, signing, upgrade or large-scale benchmark run. Permanent deletion remains disabled. PA-7.4 is next.

## PA-7.4 Retry and history

Windows build 26300, disposable catalog, two Unicode roots and three synthetic Git projects. The CLI added and scanned the roots. In the Tauri desktop, one ZIP succeeded, one project was skipped and the last destination was deliberately occupied. The summary showed the reason and one retry. Review again, approve and return took three actions with zero repeat decisions for the other projects. The first ZIP, Git metadata and source hashes stayed unchanged. A separately approved Cargo target moved to quarantine.

After restart, search distinguished same-name projects by path and date. Explorer opened the chosen bundle without extracting it and opened the moved folder. After a folder replacement the same button reported an identity failure. The clock opens cleanup history. Completed ledgers up to 32 MiB are checked against their plans and individual results. Older moves without filesystem IDs remain visible with navigation unavailable. Archive navigation rechecks ZIP bytes and, for new bundles, the stored directory identity.

Passed just history-check, the native archive and triage walks, 13 archive and 22 evidence tests, workspace Clippy with warnings denied and formatting. The debug walkthrough took 13.3 seconds for retry through return, 2.2 seconds for the archive lookup and 2.7 seconds for cleanup lookup including Explorer checks while Rust fixtures also ran. The keyboard follow-up verified Enter for a fresh review, Escape to abandon it without creating a ZIP and Space to reopen it. Earlier automation timed out on a raw Enter event and on selection during startup. The walkthrough now sends the full key event and waits for enabled controls and open dialogs. No paired timing baseline. Queue retry lasts until the summary closes. No physical disk exhaustion, full workspace test suite, installer, signing or upgrade rehearsal in this package. Permanent deletion remains disabled. Next decision is whether to repeat unsigned upgrade verification with older receipts.

## PA-7.5 Permanent build cleanup

Ordinary desktop cleanup now defaults to permanent deletion of verified generated output. One explicit Delete permanently action confirms a clean selection. Warnings require a separate selection review and code. The optional recoverable choice under Details and Squeaky Clean still use quarantine. No change to whole-project protection, checkout quarantine, archives, CLI or MCP. Existing quarantine copies remain untouched.

The engine checks the immutable selection, expiry, Git context, protection markers, local ownership and live file identities. It verifies whole-folder contents, uses Windows handle disposition on reviewed members and removes directories only when empty. It stops on failure and records results in a separate cleanup ledger. This is irreversible and a folder operation can finish partially. Recognized dependencies may contain local edits. A full backup remains advisable for anything irreplaceable.

Windows build 26300, disposable independent Git projects and private catalog storage only. Passed just action-check, including closing before confirmation, changed-output refusal, fresh approval with an unchecked target, ordinary and Squeaky Clean separation, Cargo target, two npm layouts and a Python virtual environment. No output copy remained after deletion and source and Git assertions passed. The enlarged Cargo fixture reported 8 MiB estimated allocation reclaimed. During that run the entire drive gained 27.09 MiB. Concurrent activity affects the separate Windows reading. The native history walkthrough also passed for an explicitly quarantined folder and verified ZIPs after restart.

The 35-project desktop walkthrough passed. One selection, separate approvals for 32 and 3, keyboard continuation, 35 deletion results across two logs and unchanged source and Git hashes. Reviews through completion took 201.9 seconds on the debug build with other fixtures running. No paired performance baseline. The follow-up safety cases included late tracking, sharing, locks, replacement and a partial batch stopped by a keep marker. Passed 63 catalog library tests and 26 evidence tests across runs, four disk-space tests, three selection tests, workspace Clippy, formatting and documentation validation. Compiled 162 scenarios and outlines into 194 cases across 27 feature files for syntax validation.

No installer, upgrade, signing, full workspace test suite, real project access or power-loss rehearsal. Next decision is whether to repeat unsigned upgrade verification with old recovery data and new cleanup receipts.

## PA-8.1 Cleanup without typed codes

Owner decisions on 2026-12-19: no typed codes, and Squeaky Clean renamed Deep clean. Clean and Deep clean stay as two scopes. Plan: [07](reviews/ui-ux/07-work-package-pa-8.1.md). Contract: [PA-8.1](contract.md#pa-81--cleanup-without-typed-codes). Acceptance: [clean_many_projects](../features/clean_many_projects.feature) and two new Deep clean scenarios in [squeaky](../features/squeaky.feature).

What changed: only selected entries decide how cleanup is confirmed. Clean is one button; Deep clean's ignored files are confirmed as one named batch through `confirm_cleanup`. One review covers up to 1,000 projects, inspected in snapshots of 32. Expired reviews rebuild silently for unchanged selections, and a changed selection is marked with nothing touched. A failure stops only the rest of its project. Permanent cleanups appear in Cleanup history. Sizes read KB/MB/GB. The keep-a-copy quarantine option, group selector and Review next continuation are gone from Clean.

What ran on Windows build 26300 with disposable fixtures only:
- `cargo fmt --check`, workspace Clippy with `-D warnings`, and `cargo test --workspace`: all passed. New `catalog/tests/cleanup_flow.rs` has 4 tests: unselected warnings with direct deletion and history, Deep clean named batch without a phrase, expired review rebuilt or refused on change, and 41 projects in one review with a locked file failing only its own project (39 of 40 deleted). One earlier evidence test was rewritten for the selected-only rule.
- Desktop walks against a separately built debug exe (`PA_FIXTURE_BIN`): continuity, recommended, cargo, python and dependency cleanup, actions, history, retry-root, output sizes and the space tests all passed. Continuity cleaned 35 projects with one review and one confirmation in 96.6 s including inspection, against 201.9 s for 32 plus 3 in PA-7.5 on a busier machine. Not a paired benchmark.
- Source and Git hashes of every fixture were unchanged where walks check them.

Not run: `verification/scale.mjs` (edited to expect no group selector), the archive and removal walks, installer, upgrade, real projects. Coverage change: the history walk checks a permanent cleanup record; opening a legacy quarantine location is covered only by the Rust history test now. To build beside a running app, pass `--target-dir` rather than setting `CARGO_TARGET_DIR`: Projectarium reads that variable as shared cache configuration, and two policy unit tests fail under it.

### Deep clean rework after owner feedback (2026-12-19)

Owner feedback: Deep clean refused a project with no first commit, offered only a few file names, and listed every item in the review. Changes, recorded in the [contract](contract.md#deep-clean-scope-owner-decision-2026-12-19-second-round):
- No first commit is needed for either scope. Damaged Git metadata still blocks.
- Deep clean offers build output plus every untracked item the project's own `.gitignore` files match, any name and depth. Ignored folders go whole when every member qualifies, otherwise file by file. Everything starts selected and is deleted permanently (no quarantine) with the same revalidation and handle-bound deletion as Clean.
- Still kept: tracked or staged files, personal and `info/exclude` rules, negated rules, nested repositories, links, keep markers, shared locations and private-looking names such as `.env*` and key files.
- The review shows the total and one button; the list and checkboxes are under "What will be deleted". The separate risky-item confirmation step is gone.

What ran: fmt, workspace Clippy `-D warnings` and `cargo test --workspace` all passed, including new tests for a repository with no commit (folder, nested and root files deleted; `.env` kept) and for a mixed ignored folder (tracked and `.env.local` kept). Four existing tests were updated to the wider scope. All nine desktop walks and the space tests passed against a separate debug build. The recommended walk failed once on a timing race between the automatic recheck and the Check again button; the step was made order-independent and then passed six runs in a row, with one further 15 s timeout seen once and not reproduced. Not run: `scale.mjs`, archive and removal walks, installer, real projects.

Remaining risk: Deep clean now deletes anything the repository's own rules ignore, including hand-written notes that happen to match a rule. The only safeguards are the exclusions above and the details list. A Recycle Bin option is PA-8.4.

### Clean and Deep clean in the folder menu (2026-12-19)

Owner request: right-clicking a project now offers Clean… and Deep clean… below Copy folder path and Open in Explorer. Each opens the same review as the project's Clean button, for that project only, and nothing runs until it is confirmed. The items are disabled, with a reason, while another task runs, for a stale project and for a project protected from cleanup. Locations don't offer them. Scenarios are in [project-grid](../features/project-grid.feature). `walk.mjs --desktop --native` passed with the new menu step. It opens both reviews and closes them without cleaning. A stale "Sizes are apparent" check in that walk was updated to the current wording; this walk had not been run earlier in PA-8.1.

### Lighter cleanup dialog (2026-12-19)

Owner approved suggestions 1–4. The dialog now opens at once with progress. Clean and Deep clean are a toggle at the top that shows each total; the other scope is measured in the background for up to 8 projects. The main view is a headline total, one sentence and one button, and the list, Not cleaned reasons, tracked notes and evidence share one Details section. A cleanup without problems closes the dialog and shows a dismissible notice with the reclaimed space. Engine: the other scope's draft for the same checkouts is kept as a standby, so either can be confirmed ([contract](contract.md#one-review-with-two-scopes-owner-request-2026-12-19)). New Rust test `switching_between_clean_and_deep_clean_keeps_both_reviews_usable`; three scenarios added to [clean_many_projects](../features/clean_many_projects.feature).

What ran: fmt, Clippy `-D warnings` and `cargo test --workspace` passed. All ten desktop walks (including `--desktop --native`) and the space tests passed against a separate debug build. Found and fixed while walking: two inspections at once made the engine report "Catalog busy", so inspections now queue, and confirming waits for any that are running. The 35-project continuity walk took 175 s while it also measured Deep clean in the background and 148 s once that was limited to 8 projects. The recommended walk still times out occasionally waiting for its result (1 of 4 runs), as before this change.

## PA-8.4 Recycle Bin for Deep clean (first slice)

Owner approved PA-8.4 on 2026-12-19. Deep clean now sends what only `.gitignore` names to the Windows Recycle Bin; verified build output is still deleted. A progress sink refuses the delete when Windows signals it would not recycle, so the item stays and is reported as not cleaned. New `catalog/src/recycle.rs`; details in the [contract](contract.md#pa-84--recycle-bin-for-deep-clean-owner-approved-2026-12-19). Dialog, notice and history say "to the Recycle Bin" / "In the Recycle Bin".

What ran on Windows build 26300: fmt, workspace Clippy `-D warnings` and `cargo test --workspace` passed. Rust cleanup tests use a simulated bin; new tests cover recycled versus deleted items in one run and an item the bin refuses. The ignored test `recycle_bin` ran once against the real Recycle Bin and passed; it left one synthetic file (`projectarium-recycle-check.tmp`) in this machine's bin. All ten desktop walks and the space tests passed; the actions walk's Deep clean step also uses the real bin and leaves a synthetic `scratch.tmp` there on each run.

Not done yet from the PA-8.4 plan: Restore and Release for legacy quarantine in history, v2 receipts with a `disposition` field, staging by handle before recycling, and the volume fixtures (small bin quota, FAT32 VHD, junction, 100k-file tree, upgrade from a 0.2.1 catalog with quarantine). The refusal path is covered only by the simulated bin; a real too-large item was not tested.

Next gate: owner review in the app of PA-8.1 and this slice, then the rest of PA-8.4 or PA-8.2.


## Fast first list and background indexing (2026-12-19)

Owner feedback after trying a large root: the first list took long, every project showed as stale, the older-projects view was empty, and sizes needed a button. Built in response, overlapping PA-8.2 (background sizing) and PA-8.9; the defined process and metrics are in [indexing](indexing.md).

- Discovery checks repositories with 8 parallel workers and publishes projects as they are found. The app re-reads the list during a scan; search and details stay available, actions wait for the scan to end.
- Stale bug: any partial pass (one unreadable folder or broken Git pointer anywhere under a root) marked every project of that root stale, and stale projects are skipped by checks, so the activity views were empty. Freshness is now per project: confirmed by the latest finished pass, partial or not. A pass in progress no longer makes anything stale.
- Checks and build output sizes are saved per project with a metadata stamp and reused until the project changes, the watcher reports a change, or they age out (30 min and 6 h). Sizes are measured automatically for every Git checkout; **Check output sizes** is gone and **Largest first** sorts. **Reindex** for a location (footer, replaces Force refresh) and for a project (details) forgets saved results.
- The watcher no longer rescans every root on any file event. Ordinary changes inside a project mark only that project; README, license and Git changes recheck that project; anything else rescans only its root.
- New roots include standalone folder projects and nested repositories by default (desktop picker; the CLI `add` flags are unchanged).
- ZIP: nothing in indexing reads archive contents. The only ZIP rule was in cleanup review, which kept `*.zip` files named by `.gitignore` as "looks like data". That rule is removed; a ZIP is now an ordinary file there. ZIPs that Archive creates and verifies are a separate feature.
- Metrics: every pass records projects by kind, folders visited, Git processes and waiting time, workers, README reads, time to first project, publish time and total. Background checks record reused versus measured, average and slowest time, and why a saved result was not reused. Shown under **Indexing details** in the location bar; `projectarium index` prints them; `just index-bench` times both on a synthetic tree.

What ran on Windows build 26300 (debug): fmt, workspace Clippy `-D warnings` and `cargo test --workspace` passed, including new `catalog/tests/indexing.rs` (partial pass keeps projects current, projects listed during a scan, saved checks reused until a change, watcher marks one project without a rescan) and updated freshness tests in `index/tests/library.rs` and `catalog/tests/service.rs`. Walks passed against a separate build: `--desktop --native` (new-root defaults), `--output-sizes` (sizes appear without a click), `--continuity`, `--recommended`, `--cargo-cleanup`, `--python-cleanup`, `--dependency-cleanup`, `--actions`, `--history`, `--retry-root`. One `--desktop --native` run failed on a WebView connection error and passed on rerun.

Synthetic benchmark (254 projects, 220 Git): scan 40.0 s to 10.7 s with the first project after 0.1 s; first background pass 55 s; repeat pass 2.4 s with every result reused. Not run: the owner's real root (any real-root timing must be read-only and authorized), `scale.mjs`, archive and removal walks, installer.

Remaining risk: the first background pass on a large root is still dominated by about 13 Git hint commands per repository; a project recheck from the watcher walks that project's subtree for nested repositories; the 30-minute and 6-hour limits are first guesses. Next gate: owner tries the large root again and reads Indexing details; then batch the Git hint commands.

## Indexing ring, README tables and Python environments (2026-12-19)

Owner feedback on the indexing build: the first list is much faster, but progress and problems were hard to see, README tables did not render, and Clean on a small project spent a long time inside `.venv` and then found nothing to clean.

- Python environments: Clean walked and opened every file in `.venv`, ran `.gitignore` checks over all of them, then verified each file against pip's install records; one extra file (hidden, scratch, not from pip) made the whole folder ineligible. Now an environment is recognized by `pyvenv.cfg` or `conda-meta/history`, sized from metadata only, reviewed as one preselected folder in Clean and Deep clean at any depth, and deleted whole. Tracked files, keep markers and protected locations still protect it. Details in the [contract](contract.md#python-environments-are-one-unit-owner-request-2026-12-19).
- Progress: a ring in the left pane with the whole-number percentage, the running stage, the checked count and a problems list with reasons. Indexing details moved under it from the location bar. See [indexing](indexing.md#progress-and-problems).
- README: a new renderer shows tables (with alignment), paragraphs, lists, task boxes, quotes, rules, bold, italics, strikethrough and code. Links stay text, images show as a label and raw HTML as text.

What ran on Windows build 26300 (debug): `cargo test --workspace` passed, including new `python_environments_are_deleted_whole_by_marker_in_clean_and_deep_clean` (pyvenv and conda environments with hidden files, an unmarked `env` folder kept, a tracked environment kept) and a rewritten policy test; older evidence tests now put the unrecognized work in `node_modules`. Walks against a separate build: `--python-cleanup` (a real `python -m venv` deleted whole), `--output-sizes` (ring reaches 100%, Up to date, details list the last pass), `--desktop --native` (README table renders, links and images stay inert), `--recommended`, `--cargo-cleanup`, `--actions`, `--dependency-cleanup`, `--history`, `--retry-root`.

Remaining risk: a conda environment that hard-links its packages releases little space; the percentage during a first scan has no earlier total to compare against. Next gate: owner runs Clean on the project that showed "Nothing to clean" and reads the ring on the large root.

## Startup changes only, faster sizes, Clean during indexing (2026-12-19)

Owner feedback: indexing still long; on the next start only changed projects should be rescanned; a "database is locked" banner; "Projects: stale" shown as a warning; the ring went from 60% to 50%; Clean could not be run; PackageCache; secrets in archives; projects removed outside the app.

- Startup no longer scans every root. `catch_up` rescans a root only when a folder its last complete pass listed changed, a project is gone or the pass never finished; other projects are compared with their saved stamp (directory listings only) and only changed ones are rechecked. Saved checks and sizes no longer expire after 30 minutes or 6 hours; activity older than its window never expires, recent activity after a day. Details in [indexing](indexing.md#startup-only-what-changed).
- Sizes come from directory listings: no file is opened (before: every file was opened twice, once for metadata and once for its link count) and the 100,000-entry limit no longer applies to sizes.
- Nested repositories: one Git listing per repository instead of `check-ignore` for each folder level, up to 1,024 folders per repository.
- "database is locked": most catalog connections failed at once when another one was writing (scan, background check, watcher, CLI). Every connection now waits up to 15 s.
- Clean: cleanup used the same lock as scans, so Clean failed with "Catalog busy" whenever a scan or watcher refresh ran, and the Clean buttons were disabled during scans. Cleanup now has its own lock, and Clean from details or the right-click menu works during a scan. After startup, changed projects are rechecked without closing an open review.
- Ring: never moves back during a pass; "stale" and "canceled" are no longer problems.
- Unity `Library/PackageCache` (next to `ProjectSettings/ProjectVersion.txt` and `Packages/manifest.json`) is deleted whole in Clean and Deep clean, like Python environments; the rest of `Library` stays.
- Archive leaves out secret files (`.env` and variants except templates such as `.env.example`, private keys and certificates, `.npmrc`, `.pypirc`, `.netrc`, credential files). The review lists them; they stay in the project. Remove Redundant Checkout refuses an archive that left secrets out, since removing the checkout would delete them.
- Projects removed outside the app: the parent folder's time changes, so the next start rescans that root and the project leaves the catalog. While the app runs, the watcher does the same.

What ran on Windows build 26300 (debug): workspace tests and Clippy `-D warnings` passed. New tests: `startup_updates_only_what_changed_while_closed` (unchanged restart, deep edit, build, removed and added project), `sizes_come_from_listings_and_include_environments_and_unity_package_cache`, `unity_package_cache_is_cleaned_as_one_folder`, `secret_files_stay_out_of_the_archive`; a size test now expects a repository inside a build folder to be counted. Benchmark on the 254-project synthetic tree: scan 7.2 s (was 10.7 s, Git calls 920 to 680), first background pass 47 s (was 55 s; activity checks 35 s of it), restart with nothing changed 0.8 s, one edited project 0.9 s plus 3.8 s to remeasure it. Walks passed against a separate build: `--desktop --native`, `--output-sizes`, `--recommended`, `--retry-root`, `--history`, `--archive` (secret left out of the restored copy), `--individual`, `--relink`, `--python-cleanup`, `--cargo-cleanup`, `--dependency-cleanup`, `--continuity`, and `--actions` three times in a row (it failed once before a fix: finishing the startup catch-up closed an open review).

Remaining risk: the first background pass is still dominated by about 13 Git commands per repository for activity hints (PA-I32). A change inside a nested repository deeper than the top level is found by the watcher or Refresh, not at startup. A project deeper than 32 folders is not summarized below that depth.

## Lock, licenses, PackageCache entries, 90% stall (2026-12-19)

Owner feedback after the previous round: "database is locked" still mid-scan; every license unrecognized; PackageCache contents listed as projects; progress stuck at 90%.

- "database is locked": every connection had a busy timeout, but write transactions began deferred and read before writing. SQLite fails such an upgrade at once when another writer committed meanwhile, without waiting. All write transactions now begin immediate, so they wait for the lock.
- Licenses: only `SPDX-License-Identifier:` lines were recognized, so ordinary license texts were "unrecognized". The standard wording of MIT, Apache 2.0, BSD 2/3-clause, ISC, MPL 2.0, GPL 2/3 and the Unlicense is now recognized (case, punctuation and line breaks ignored). `LICENSE-MIT` beside `LICENSE-APACHE` reads "Apache-2.0 OR MIT". The license stamp carries a recognizer version, so existing projects are read again on the next scan.
- PackageCache: discovery now skips generated package folders: Unity's `Library` next to `ProjectSettings/ProjectVersion.txt`, any folder named `PackageCache`, Python and conda environments. Each root records the rules version of its last complete pass (table `rules`); at startup a root scanned under older rules is scanned again once, which removes entries the new rules no longer list. No need to remove and re-add the root.
- 90%: the size queue was canceled and restarted whenever the project list refreshed (scan progress, watcher), so a large project measured near the end started over each time. The queue now lives for the whole pass and new lists only add to it. The panel shows activity checks left, sizes measured and the project being measured.

What ran on Windows build 26300 (debug): workspace tests and Clippy `-D warnings` passed. New tests: `common_license_texts_are_recognized_without_spdx_lines`, `package_caches_are_not_projects_and_older_entries_leave_at_startup`. All 13 UI walks passed against a separate build (desktop/native, output-sizes, actions, recommended, retry-root, history, archive, individual, relink, python, cargo and dependency cleanup, continuity).

Remaining risk: the lock fix is reasoned from SQLite's documented behavior, not reproduced against the owner's catalog. License texts with heavily edited wording stay "unrecognized".

## Left-out folders, .next, background rate limit, steady side pane (2026-12-19)

Owner feedback: side pane flickers; "Projects: partial · Linked or unavailable directory" after a large root; PackageCache entries still listed; is a Qt folder a cache; `.next/cache`; how each cache should be deleted; deletions inside a root rescanned it and took long; rate-limit background updates.

- "partial · Linked or unavailable directory" came from a folder whose `.git` file points to a Git directory that no longer exists (for example a worktree or submodule whose repository was moved). Any folder like that made the whole pass partial, and a partial pass never removes entries, which is why the PackageCache entries stayed after the rules change. Folders that are linked, unreadable or hold a broken Git pointer are now left out and counted (`Counters.skipped`, shown in Indexing details); the pass completes and removes entries it no longer finds.
- The Qt folder (checked read-only): `qt6` is the Qt 6 source super-repository; `qtmqtt` is one of its 51 registered submodules (`.gitmodules`, mode 160000). It is source, not a cache. Submodules are listed as their own projects.
- `.next` beside a Next.js project (`package.json` with a `next` dependency or a `next.config.*`) is cleaned as one folder in Clean and Deep clean, like Python environments and Unity's PackageCache.
- Watcher: a folder outside every project that disappears (moved out or deleted) no longer rescans its root: projects that were inside it leave the catalog directly, and the parent's saved listing time is updated so the next start does not rescan either. A project folder deleted while the app runs is dropped the same way. Other rescans the watcher starts happen at most once every 3 minutes (`PROJECTARIUM_RESCAN_GAP_MS` overrides for tests), covering every change seen meanwhile.
- Side pane: the indexing panel always has four one-line text rows with fixed-width digits, long names end in an ellipsis, and the pane reserves room for its scrollbar, so changing numbers no longer resize it.

Deletion notes (from vendor docs and issue trackers): Unity's Library/PackageCache must be deleted with the Unity editor closed; deleting while it is open can crash the editor. Unity rebuilds it on the next open. `.next` should be deleted with `next dev` stopped; the next build is slower, and a deployed build must be rebuilt first. pnpm's `node_modules` holds hard links and, on Windows, junctions into a shared store; removing it must not follow junctions (the cleanup engine never follows links). Python virtual environments can be deleted whole; a conda environment created with `conda create -n` stays listed in conda's environments.txt until `conda env remove`. Cargo `target` should not be deleted during a build (Cargo holds `.cargo-lock`).

What ran: workspace tests and Clippy `-D warnings` passed; new tests `a_broken_git_pointer_is_left_out_without_a_warning`, `next_build_output_is_cleaned_as_one_folder`, `removing_a_folder_outside_projects_needs_no_scan`; three discovery tests now expect left-out folders to be counted, not a partial pass; the watcher tests passed three times in a row. All 13 UI walks passed; `--retry-root` sets `PROJECTARIUM_RESCAN_GAP_MS=0` because it checks that a background rescan reaches an open review.

Remaining risk: Clean does not yet detect a running Unity editor or `next dev`; it relies on the review text. A broken Git pointer that the owner would want fixed is only visible as a count in Indexing details.

## Tool folders, submodules, right-click Clean, faster review and restart (2026-12-19)

Owner feedback: licenses fixed. `.agents` and `.devenv` listed as projects (PA-I38), Qt submodules listed (PA-I39), right-click Clean named another project (PA-I40), Clean slow although indexed (PA-I41), restart looked like a full re-index (PA-I42). The owner's first bullet was cut off.

- PA-I38: dot folders are never folder projects, and no folder below a folder project is one (repositories inside still are). Rules version 3: each root is scanned once more at the next start.
- PA-I39: the Qt `qtmqtt` folder is a registered submodule of the Qt 6 source repository. Submodules are now hidden in the list unless Filters › Show submodules is on.
- PA-I40: reproduced in the desktop walk. Clean from the right-click menu did not change the selection, so the details pane kept the previously selected project, and its heading showed a README title (copies share README titles). Clean now selects the right-clicked project; the details heading is the folder name, with a different README title shown beneath it.
- PA-I41: indexing measures sizes from listings, but Clean must still prove each item is safe to delete (Git ignore rules, tracked files, links, locked files), so it cannot reuse the size pass. Faster now: files checked on 8 threads; ignore rules asked once per ignored folder and inherited below it. Synthetic 9,000-file project (release build): 2.6 s to 1.2 s.
- PA-I42: startup listed each project's files three times (change check, activity check, size). While the watcher runs, a project's stamp is kept until the watcher reports a change (15-minute cap). The first start after this update rescans every root once (rules 3); later starts with nothing changed only compare stamps.

What ran: workspace tests and Clippy `-D warnings`; new test `tool_folders_and_folders_inside_a_folder_project_are_not_projects`; the desktop walk now right-clicks a project other than the selected one and checks the dialog and details name it. All 13 walks pass after removing the background review.

Tried and removed: preparing the review in the background while a project is viewed. It held the action lock and raced a changed-folder recheck in the recommended walk. Remaining risk: Restart time on the owner's real roots is not measured here (no real-root runs).

## pnpm and Next.js reviews, skill folders, folder project nesting, indexing rules (2026-12-19)

Owner feedback: Deep clean on one project took very long (PA-I43); check skill folders; below a non-Git folder project only Git repositories are projects (PA-I44); write detailed indexing rules and research weak spots.

- PA-I43, measured read-only on the owner's project: pnpm `node_modules` (38,000 files hard-linked into pnpm's store, 2,100 junctions) and five Next.js build folders under other `distDir` names. Every linked file became a blocked item, so after 53 s (Clean) or 84 s (Deep clean) the review hit the 5,000-item limit and offered nothing. Now pnpm `node_modules` is one entry, left alone and not sized, and `.next-*` build folders are recognized by Next's own files. Same project: 1.7 s and 1.1 s. Its Next.js 16 build folders contain Turbopack junctions to packages, so they are shown with that reason and not cleaned (decision R4.7).
- PA-I44: folders with `SKILL.md` are never projects; below a folder project only Git repositories are, also when the selected location is one. Rules version 4 rescans each root once.
- [Indexing rules](indexing-rules.md): every rule with its state, plus researched weak spots (pnpm, Next.js 16, worktrees, CACHEDIR.TAG, other ecosystems).

What ran: discovery and cleanup tests including the new pnpm and second-build-folder test, full workspace tests, Clippy and fmt; walks below. The owner's project was only listed and timed through the read-only review (no cleanup).

Next: owner decides R4.7. Then R2.10 (Git repositories inside `docs`) and one ecosystem at a time from section 7.

## node_modules and build folders cleaned whole (2026-12-19)

Owner: after the previous fix, Deep clean on the pnpm project offered only 7.6 MB because `node_modules` was set aside, which missed the point of the app (PA-I45).

- Cause: the delete step refused any folder containing a link, and checked `node_modules` and `target` file by file with hashes, capped at 32,768 files and 4 GB. pnpm `node_modules` (junctions and store hard links) and Next.js 16 build folders (Turbopack package links) could never pass, and large npm or Cargo folders hit the cap.
- Now `node_modules` beside `package.json` or `pnpm-workspace.yaml`, `target` beside `Cargo.toml`, and `.next`/`.next-*` build folders are whole units, like Python environments: listed by metadata, revalidated before deletion, every member opened for deletion first so a locked file stops it before anything goes. Junctions and symbolic links inside are deleted as links (handle opened on the link itself, tag must be a junction or symbolic link); hard-linked files lose only this name. Cloud placeholders, protected locations, tracked files, a nested Git repository or a `.projectarium-keep` marker inside still stop it, and a review warning says which. Revalidation fingerprints every member (path, size, time), so any change after the review stops the deletion. Archives leave out every file of a whole folder.
- Owner's project, read-only review: Clean now offers `node_modules` (781 MB apparent) and six Next.js build folders (about 1.3 GB) in 7 s. pnpm shares many package files with its store, so the result reports what was actually freed.
- AGENTS.md now starts with the main objectives (reclaim space first, never lose user work, fast discovery, real layouts); CLAUDE.md added; [hand-off](handoff.md) prompt written for a review and gap-closing round with subagents.

What ran: new test `pnpm_packages_and_a_second_next_build_are_cleaned_without_touching_link_targets` (junctions into the package tree and to a store outside the project, 50 hard links; the store is intact afterwards); older per-file tests in `policy`, `evidence`, `cleanup_flow` and `preview/tests/real_git.rs` rewritten for whole folders (a locked file, a hard link outside, a junction outside, a tracked file, a nested repository); the `--actions` walk now expects `target` deleted whole. Full workspace tests, Clippy, fmt, prettier and all 13 walks pass. No cleanup ran on a real project.

Remaining risk: a read-only file inside a unit stops the deletion part-way (Windows refuses delete on read-only files); not seen in fixtures. The review shows apparent size; actual freed space for pnpm is known only afterwards.


## PA-8.5 kickoff
Four Windows fixture reviews completed. Reproduced a mixed separator shell failure, a private file lost inside a dependency tree, and four spurious projects. Ownership and exit gates are in the plan. No real project actions.

### PA-8.5 package checks
The generated-unit Git test went from zero to three units. Safety reproduced a lost private file and a file inserted after preflight, then passed both regressions. The Windows parser test now accepts slash-delimited nested input. The mixed discovery fixture dropped from 313 rows to the expected 309. Both restarts avoided rescans. Integration found the Recycle Bin flag was populated only on confirmation. The review now predicts the same disposition without changing the stored draft. UI and desktop builds, formatting and strict Clippy passed. The first concurrent actions walk timed out waiting for the Clean receipt. Repeat in isolation before closing.

### PA-8.5 integrated Windows gate

- [Space](reviews/2026-12-gaps/space.md) covers 18 disposable Git layouts before and after. Clean gained 3 MiB for a custom Next build, 2 MiB for CMake and 3 MiB for Godot in separate fixtures. The 40,000-file dependency fixture reported 156.25 MiB reclaimed, with the store intact. The debug review took 16.95 s and confirmation 72.94 s. No owner project was touched.
- [Safety](reviews/2026-12-gaps/safety.md) and [usability](reviews/2026-12-gaps/usability.md) cover private names, membership revalidation, native path conversion and the mixed receipt. The actions walk passed on a separate retry after the timeout, including a real Recycle Bin operation for three tiny synthetic files. The bin was not emptied.
- [Discovery](reviews/2026-12-gaps/discovery.md) matched 309 expected paths. After competing tests finished, scan took 1535 ms and restarts took 663 ms unchanged and 838 ms after one edit. Rules 5 triggers one rescan per root. Different load prevents a speedup claim.
- Passed cargo fmt --all --check, locked offline workspace all-target Clippy with warnings denied and locked offline workspace tests under target/pa81t (219 passed, four ignored by default including three benchmarks and a real-bin test). The UI production build and locked offline CLI and desktop build under target/pa81 passed. All 13 CLAUDE.md walks passed including desktop with native, output-sizes, actions, recommended, retry-root, history, archive, individual, relink, python-cleanup, cargo-cleanup, dependency-cleanup and continuity. The 35-project review through confirmation took 142828 ms and source and Git hashes were unchanged.
- Next gates are PA-I47, I53 and I54. Require positive output evidence for remaining ecosystems. Test provider placeholders and replacement races. Same-metadata edits, partial deletion, legitimate dependency files with private names and debug confirmation time remain risks. No live cloud provider, non-Windows platform or installer verification this round.

## PA-8.6 kickoff
Resumed the uncommitted PA-8.5 tree. Focus on nested bare repositories and positive evidence for .NET, Gradle and Flutter output. The prior synthetic reviews offered zero Clean bytes for these layouts. The plan lists deferred layouts, safety and performance gates.

### PA-8.6 Windows compiler and safety checks

Clean previously offered no output on the three [compiler fixtures](reviews/2026-12-gaps/space.md#pa-86-compiler-fixtures--windows). It now offers 4 MiB from .NET bin and obj together, 2 MiB from Gradle build, and 2 MiB from the Flutter compiler cache, each in a separate disposable project. Confirmed four compiler folders and Cargo target together through the app. The generic names alone do not qualify. A linked configuration, mixed source entries and changed Gradle marker were tested. No packages were installed.

The [safety checks](reviews/2026-12-gaps/safety.md#pa-86-protection-and-freshness) caught two defects. A bare repository was initially included in a whole unit. Both modes now preserve it. After a nested assembly grew offline, the saved size stayed at 2 bytes while the review found 1048577 bytes. The restart test now gets the correct size and no root rescan. Project membership is unchanged, so rules remain at 5.

The initial workspace run passed 222 tests with four ignored by default. After the compiler stamp addition, five generated-unit tests, seven indexing tests and ten preview tests passed. The full workspace run predates that stamp change. Formatting, strict workspace Clippy, the production UI build and the isolated desktop and CLI builds passed. The final actions and output-sizes walks passed after a fixture profile lock retry change. Verification uses synthetic files and a separate app profile. The real Recycle Bin can contain tiny test files.

Suggested checks on the test build
- Open Clean on a representative project. Compare the card estimate to the offered folders and look for a reason in Details if a folder is missing. Review alone leaves the project untouched.
- For Deep clean, use disposable ignored files at the root and beneath a folder with spaces. Verify the split between permanent deletion and recycling. Keep an unignored neighbor as a control.
- After rebuilding with the app closed, compare the card estimate and the next Clean review. A useful report includes only the tool, relative output layout, elapsed time and redacted reason.

### PA-8.6 app gate
All 13 CLAUDE.md walks passed across the round. The final build repeated actions, output-sizes and continuity after the restart change. The first batch run stopped with an unsettled await, the second timed out awaiting the receipt, and the standalone retry passed without changing the batch timeout. That run took 178157 ms from opening review through completion for 35 projects, with one confirmation, cleared selection and unchanged source and Git hashes. Batch performance remains open. The two earlier failed profile disposals left WebView data outside the workspace. Automatic approval review blocked the subsequent recursive removal request. No real projects were cleaned and no owner app was stopped.

## PA-8.7 kickoff
Owner reports slow Deep clean preparation. No checkout named yet. Initial Windows debug measurements on a disposable pnpm and Next tree with 12 units and 10 ignored folders were 925 ms for preview and 8039 ms for a selectable Deep clean draft. Adding 40,000 files raised these to 3360 ms and 19053 ms. Timings are separate calls, not additive.

### PA-8.7 Deep clean preparation measurements

Windows debug build, local synthetic Git projects only. Preparation ends when the desktop confirmation button enables or the catalog returns its selectable draft. No confirmation is included in these timings. Opening the menu from one card uses Deep clean directly. Switching from Clean can also wait for the first scope to finish because the UI serializes inspection requests (ui/main.tsx, inspection and inspect).

| Fixture | Before | After | Unchanged result |
| --- | ---: | ---: | --- |
| Desktop right-click Deep clean | 7168 ms | 2098 ms | 18 selected, checkout digest unchanged |
| Catalog pnpm + Next | 2260 ms | 1273 ms | 3 choices, 4174 B |
| Catalog with 12 generated units | 4372 ms | 1478 ms | 13 choices, 4234 B |
| Same with 10 more ignored folders | 8039 ms | 1624 ms | 23 choices, 4294 B |
| Same with 40,000 more files in node_modules | 19053 ms | 4072 ms | 23 choices, 164294 B |

Run `just review-speed` to repeat the desktop measurement. It uses a disposable catalog, opens Deep clean via the project menu, waits for the ready button, checks the selected count and closes without applying. The separate temporary catalog driver extended the pnpm junction fixture with hard links, secondary Next outputs, an ignored notes lookalike and 400 packages of 100 four-byte files each. Each row timed one invocation after a separate preview. Before and after are single runs under variable load, not a distribution or a prediction for a particular checkout.

The preview alone for the largest tree took 3360 ms before and 1648 ms after. Previously policy::eligible ran a second full Deep clean inspection on the report just created. Each directory_choice then repeated ls-files and ls-tree and each ignored folder ran two check-ignore queries again. The draft now reuses its checkout's freshly verified tracked paths and local rules. Generated-file sizes come from directory listings. Windows protection checks resolve a path once for the two vetoes. Per-member review keys use exact OS strings. The initial attempt to use listing metadata for directories failed the pnpm confirmation test because a directory reported zero bytes in the listing and 8192 by handle. Direct directory checks were restored. Archive, checkout revalidation and per-entry confirmation still obtain fresh evidence. A changed ignore rule or a newly staged dependency blocked the synthetic confirmation.

Remaining work includes measuring the owner's layout if named, prefetch queue delays for the alternative mode, batch serialization, and the cost of hashing large ignored files. Do not reuse evidence across confirmations.

The Windows integration gate passed formatting, workspace all-target Clippy with warnings denied, UI and isolated desktop/CLI builds, workspace tests (224 passed, four ignored by default), the new review-speed walk and all 13 standard walks. The 35-project Clean walk took 138327 ms from opening review through completed confirmation. It preserved source and Git hashes. This includes execution and does not establish the preparation time for a Deep clean batch. PA-I58 stays open for comparison with the actual owner layout. No owner project was inspected or modified. No discovery rules changed.

## PA-8.8 · Saved cleanup reviews on Windows

The desktop prepares both scopes after an explicit selection settles. A saved review gets new IDs and a Check again action. Review reuse is per checkout and mode. On a miss, unchanged generated folders under watch can supply their member evidence and byte totals to either scope. Git and the remaining items are inspected live. Application still rechecks everything selected. A disk-only review first rebuilds its evidence and matches the selection to live choices.

Measured on disposable Windows debug fixtures. These are single runs with variable load. No owner checkout was used.

| Fixture | First | Repeat | Restart | Change |
| --- | ---: | ---: | ---: | --- |
| Deep clean menu, 18 selected | 1638 ms | 95 ms | — | Pre-change opening took 1460 ms |
| Deep clean catalog, 35 Git projects | 46108 ms | 251 ms | — | One changed dependency took 1351 ms with 34 hits |
| Deep clean catalog, npm with 40,000 additional files | 1953 ms | 7 ms | 55 ms | Source edit 1184 ms, nested edit 2161 ms |
| Optional NTFS capture alone, 40,000 files | 200 ms | — | 44 ms for replay | Nested and external hard-link writes rejected |

The final menu walk also forced Check again and retained all 18 selected entries. The 35-project benchmark ran alongside other verification work. The npm fixture offered 160173 apparent bytes, then 160175 after the nested edit. PA-8.7 used a different pnpm and Next layout, so its times are not directly comparable. The desktop did not get faster on the initial cold pass in this sample. Its first repeat missed because protected items were treated like a failed inspection. Keeping their reasons alongside valid choices fixed that regression. Repeat with just review-speed and just inventory-speed. Neither benchmark confirms deletion.

The journal probe used the unprivileged control code with no request for elevation. The separate 40k cursor occupied about 688 KB of JSON. This mechanism is opportunistic. Busy volumes can exhaust the replay budget, and unsupported filesystems or missing subscriptions require a new inspection. Watcher silence is imperfect, especially for hard links written outside the root. External Git settings can change independently. Always revalidate before acting. After a source edit the folder hint avoids reconstructing the member map, but the journal capture still enumerates metadata and the checkout still needs Git checks. The cache accelerates review preparation only. Large cold reviews and confirmation are still expensive.

The initial integration pass completed all 13 isolated desktop walks, workspace tests, formatting, Clippy with warnings denied, UI build and desktop/CLI builds. The Clean continuity walk prepared 35 choices in 38766 ms and completed in 151691 ms including confirmation. It preserved the Git and source hashes. A separate restart regression then exposed a missing live Explorer reference for Clean reviews containing a tracked dependency. Disk reuse now skips Clean reports that offer tracked navigation. The next open establishes that reference from Git and the session can reuse it. The seven inventory tests and directory replacement check passed after this correction.

Final gate after the navigation fix. Windows cargo fmt --all --check, offline locked all-target workspace Clippy with warnings denied, UI build, isolated desktop and CLI build in target/pa81 and workspace tests in target/pa81t passed. Workspace total 238 passed, 7 ignored by default. The two inventory benchmarks and journal benchmark ran separately during development. All 13 standard walks passed again (desktop native, output sizes, actions, recommended, retry root, history, archive, individual, relink, Python, Cargo, dependencies and continuity). With concurrent verification the 35-project Clean review took 59312 ms to prepare and 206381 ms through completion. The source and Git hashes matched. The updated review-speed walk under concurrent load measured 3909 ms first and 103 ms repeat. After the other tests finished it measured 1450 ms first and 101 ms repeat. Both preserved all 18 choices and passed Check again. No owner project actions, release build or installer verification. Discovery rules stayed unchanged.

## PA-8.9 · Startup, generated output and flexible confirmation

Windows debug, disposable real-Git projects unless explicitly noted. All times below are individual observations. Concurrent verification affects wall times. Git durations accumulate across workers and nested stage times overlap.

| Operation | Before | After |
| --- | ---: | ---: |
| Unchanged catch-up on one explicitly authorized Git root, read-only | 342 ms | 21 ms |
| 40-repository startup fixture, 51 listed projects, first scan | 2183 ms | 1900 ms |
| Same fixture, first background checks | 13557 ms | 11123 ms |
| Unchanged restart / restart after one edit | 185 / 387 ms | 116 / 290 ms |
| Deep clean catalog, 35 Git projects, first / repeat | 46108 / 251 ms | 8702 / 186 ms |
| Same batch after one dependency edit | 1351 ms | 1072 ms with 34 hits |
| npm with 40000 extra files, cold / repeat / restart | 1953 / 7 / 55 ms | 1911 / 6.1 / 54.1 ms |
| npm after source / nested edit | 1184 / 2161 ms | 1151 / 1812 ms |
| Desktop Clean, 35 projects, prepare / complete | 38766 / 151691 ms | 11116 / 75931 ms |

The ordinary root used to spend 334 ms rescanning because a non-nested Git root lacked a traversal record. The corrected pass spent 12 ms comparing and did no discovery. The separate 51-project fixture reused 50 projects after one edit. First checks still launched 596 Git processes with 34195 ms cumulative Git time. Activity took 8484 ms and sizing 2588 ms. Seven unsupported folder sizes now count as skipped. Catch-up loads stamps in bulk. Source summaries and change stamps skip package interiors. The grid keeps earlier estimates and stable row and column geometry while updates arrive.

Across three batch reviews, 36 inspections and 69 reused checkouts, 9957 ms wall time included 22605 ms accumulated project preview work, 10227 ms choice work, 385 ms journal capture and 54 ms unit work. Four independent projects can prepare or preflight concurrently. A live inspection shares current tracked evidence and the generated member inventory with sizing. Exact size measurement, optional NTFS capture and live tree validation still enumerate metadata. The 40k source-edit results varied between 1151 and 1236 ms, close to the 1184 ms baseline. Reproduce with `just startup-speed`, `just inventory-speed` and `just review-speed`.

Clean reused a 31-day-old estimate and refused to apply changed evidence. Deep clean retains the bounded journal fallback. A missing generated leaf earns a zero-byte receipt after parent and checkout checks. A mixed receipt test failed when live refresh minted new selection IDs. The corrected receipt preserves reviewed IDs only after matching. A desktop walk moved the folder between review and confirmation and verified that the moved copy survived. Repeat with `just absent-check`.

Recognized installed dependencies, Cargo target, Next.js output and Unity PackageCache now include private-looking untracked names. Keep markers, nested repositories, tracked files, protected locations and placeholders still block removal. Generic data directories remain outside this exception. A failing Deep clean fixture exposed separately offered database companion files. The corrected test kept all 16 protected files and recycled an unrelated scratch file. The desktop actions walk also preserved an ignored database and three companions. The inventory fingerprint changed. Discovery rules did not change.

PA-I58 remains open. A new `just confirmation-speed` probe observed 136 Git launches per mode for four single-output checkouts after review, 34 per folder. With concurrent verification Clean took 11772 ms (1696 preflight and 4434 per-item preview in aggregate) and Deep clean took 7725 ms (1417 and 2628). Both deleted only disposable package trees. The preflight and per-item inspection each establish Git and policy state, followed by another revision check at mutation. Investigate redundant launches within each boundary first. No real checkout cleanup or installer test.

Final verification. All 13 Windows walks passed on the isolated build in target/pa81, including native desktop, actions, recommended, output sizes, retry root, history, archive, individual, relink, Python, Cargo, dependency and continuity. Both continuity runs preserved source and Git hashes and cleared the selection with one confirmation. The earlier run took 16831 ms to prepare and 104718 ms total. The final timings in the table include concurrent verification for continuity. UI build, CLI and desktop builds, cargo fmt, all-target workspace Clippy with warnings denied, workspace tests in target/pa81t (248 passed and 7 ignored at that run), seven Node checks and docs validation passed. The additional ignored confirmation benchmark was added during that workspace run. Clippy and formatting passed again, then all 11 inventory tests including the three timing probes passed serially.

Without competing test jobs, the 18-choice desktop review took 1265 ms first and 88 ms on repeat, with Check again verified. The table uses the serial startup and catalog measurements. Confirmation for four projects took 5925 ms for Clean and 5603 ms for Deep clean. Both still launched 136 Git processes. The 40k fixture offered 160173 logical bytes unchanged and 160175 after the nested edit. No estimate of real project savings was collected.

## 2026-12-20 · PA-8.10 handoff

PA-8.9 is the last tested build. Its output-sizes walk covered the grid and saved sizes. The owner still sees the right pane move when Pause appears and the left pane shift as percentage text changes. PA-I64 is reopened. The existing control swaps among no button, Pause and Resume checks in `ui/main.tsx`. Reproduce both transitions at a fixed window size.

The owner reports checks recur too often. The watcher can notify the UI of changed IDs and call `refresh_project` for queued paths. The design also describes periodic reconciliation. Trace actual triggers before changing timers. The requested behavior is to update remaining stored estimates on cleanup, mark affected projects pending and defer ordinary work until the next scan. Verify unchanged projects skip expensive work. Keep immediate safety invalidation and live confirmation.

PA-I66–69 cover refresh scheduling, unchanged-project verification, a cleanup quick filter for older projects and suggested right-click focus. Existing Older projects sorting uses build output. Verify how much is actually eligible per scope before presenting cleanup potential. PA-I58 remains open at 34 Git launches per single-output checkout during confirmation. See [plan](plan.md) and [handoff](handoff.md).

This was a documentation pass. No implementation, new desktop reproduction or performance run. The cadence, ranking tie-breaker and interaction with batch selection remain design decisions.

## PA-8.10 kickoff

Resumed with only the staged PA-8.10 documentation in the tree. It is preserved. The lead added the shared pending queue, saved potential reader and three desktop commands before parallel work. Ownership is in the [plan](plan.md#pa-810-kickoff--confirmed-ownership-and-shared-interface).

Windows debug baseline on the PA-8.9 code, serial, disposable fixtures:

| Probe | Result |
| --- | --- |
| `just startup-speed`, 51 projects | first scan 1376 ms, first checks 8421 ms with 596 Git launches, unchanged restart 136 ms, one edit 282 ms |
| `just inventory-speed`, 40k npm | cold 2056 ms, warm 7.7 ms, source edit 1479 ms |
| `just review-speed`, 18 choices | first 1028 ms, repeat 91 ms |
| `just confirmation-speed`, four outputs | Clean 4378 ms, Deep clean 4644 ms, 136 Git launches each |

## PA-8.10 · Scheduled checks, cheaper confirmation and a steadier desktop

Windows debug, disposable real-Git fixtures, timings run serially after all other verification finished. No owner project was inspected or changed.

| Operation | PA-8.9 baseline | PA-8.10 |
| --- | ---: | ---: |
| Idle scheduled pass, 51 projects | full rescan every 15 min, ~104 Git, ~2.4 s, all review evidence dropped | 52 ms listing check, 0 Git, 0 walks, no evidence dropped |
| 200-write burst, nested edit, writes in `target`/`node_modules` | measured ~0.4 s after settling, again on each full rescan | one pending mark, one measurement at the pass (11 Git) |
| 40,000-file `node_modules` deleted | 4 full rescans, 419 Git | one mark, one measurement at the pass, 11 Git |
| Confirmation, four outputs, Clean / Deep clean | 4378 / 4644 ms, 136 Git each | 2690 / 2875 ms, 88 Git each (34 → 22 per unit) |
| Unchanged restart / one edit (51 projects) | 136 / 282 ms | 124 / 257 ms |
| First checks, 51 projects | 8421 ms, 596 Git | 8625 ms, 596 Git (unchanged path) |
| 40k npm cold / warm / source edit | 2056 / 7.7 / 1479 ms | 1510 / 6.1 / 794 ms |
| Desktop Deep clean ready, first / repeat | 1028 / 91 ms | 817 / 102 ms |
| Desktop Clean, 35 projects, prepare / complete | 11116 / 75931 ms (PA-8.9 under load) | 4524 / 29053 ms |

Change detection. Every event still invalidates in-session cleanup evidence at once. An event inside a project now only marks it pending (persisted, reason `changed` or `metadata`) and emits `analysis-pending`. The 15-minute pass compares walked-folder times and stamps without Git, escalates per root only when something moved, then reports pending projects once through `analysis-changed`. Check now runs the same handling immediately. Restart reconciles pending marks once through catch-up. New folders outside projects still scan their root promptly so new projects appear. Lost events trigger the cheap check and drop session coverage. Integration found a self-retrigger: Windows reports a directory timestamp hint when a project folder is listed, so each measurement marked its own project pending again. Hints no longer count as changes. A watcher unit test and the `--schedule` walk cover it. Agent A also fixed catch-up skipping stamp comparison in rescanned roots and per-kind reuse after a change.

Cleanup. A live boundary reads the Git index once and shares it across its tracked set, policy and tracked-path checks, bracketed by fresh HEAD and index reads. A generated-folder removal runs one final Git, rule and location check before the first removal instead of three. Receipts lower saved Clean and Deep clean estimates once (completed and already absent folders leave both scopes, failed and unchosen stay, repeated receipts ignored) and mark the projects pending. Tests cover full, partial, absent, unchecked, both modes, repeat and restart. Staged files and same-size content changes after preflight still block only that project.

Desktop. Both panes and the results list showed 0 px movement through checking, Pause, Resume checks, changing percentages, errors and completion at 1000×700 and 1680×960 at 100 %, 1000×700 at 125 % and 1280×800 at 150 % (before: right pane +130 to +166 px, left pane +23 to +41 px). The Most space view lists older projects by one saved estimate (Deep clean review if saved, otherwise Clean), largest first, oldest first on ties, with blocked, nothing found, unknown and changed labelled. It reads saved estimates only. A blocked review outcome is now saved for display, and a Clean review's eligible total replaces an older apparent size. Opening the context menu focuses the row and shows its details, keeps checked boxes and names the scope.

Gates passed: cargo fmt, workspace all-target Clippy with warnings denied, workspace tests in target/pa81t (259 passed, 10 ignored), UI build, isolated desktop and CLI build in target/pa81, all 13 CLAUDE.md walks, `--pane-stability`, `--space-filter`, `--context-menu`, `--schedule`, `just absent-check`, node checks (potential, space, continuity) and the five timing recipes. Continuity preserved source and Git hashes with one confirmation.

Not verified: writes through a hard link from outside a root stay invisible to the watcher and stamps (confirmation's live recheck is the protection). Without the periodic evidence drop, a silently lost event inside a generated folder keeps an in-session review until confirmation refuses it. The NTFS journal gap was not re-exercised. The Most space unknown and blocked sections were checked by unit test and fixture, not on a real library. Edits now show as changed for up to 15 minutes unless Check now is pressed. No release build or installer.

### PA-I70 · Owner-named checkout blocked by stale worktrees

Read-only check of an owner-named checkout. Its `.git/worktrees` held two registrations from a Linux container whose folders never existed here. Any such entry blocked both scopes. Cleanup now blocks only a worktree registered inside the checkout or an unreadable registration, in preview and in eligibility at confirmation. A read-only preview through a disposable catalog then showed no blockers and about 19.7 GiB in three generated folders. A new real-Git test covers an outside worktree, a stale foreign registration and a worktree inside an ignored folder holding unsaved work. Workspace tests 260 passed, Clippy clean, and the actions, dependency, Cargo and native desktop walks passed. No cleanup was run on the owner's checkout.

### PA-I71 · Deep clean refused a generated folder that a tool had touched

An owner-named checkout reported "Something changed since this review opened" at confirmation. A read-only check showed two back-to-back reviews identical (346 Deep clean entries) and a passing recheck, so the refusal came from content drift inside generated folders: confirmation compared each whole `target` or `node_modules` tree byte for byte, and a review rebuilt after five minutes or a restart matched entries by exact size. A build or editor check writing into `target` therefore failed the batch. Now a recognized generated folder is revalidated at confirmation by folder identity and continued eligibility, and its evidence is refreshed. Git state, keep markers, staged or tracked files, protected locations and links still stop it, and a replaced folder still counts as changed. Within the run each item keeps the strict check. A new test cleans a `node_modules` rewritten after review and still refuses an edited ignored note; nine tests that used content drift now stage or track the file. Workspace tests 261 passed, Clippy and fmt clean. The actions, recommended (now replacing the folder), dependency, already-absent, Cargo, Python, continuity, native desktop and output-sizes walks passed. Nothing was run on the owner's checkout.

### PA-I72 · Library sweep for false cleanup blocks

The owner asked why false alarms keep happening. A read-only sweep of all 305 configured projects (both scopes, throwaway catalog, review and recheck, nothing deleted) counted every block by reason. Each was sorted into a real risk or a false alarm, now written down in the indexing rules under "What counts as a real risk".

| | Before | After |
| --- | --- | --- |
| Clean offered | 387.0 GiB in 44 projects | 460.1 GiB in 61 projects |
| Deep clean offered | 390.7 GiB in 113 projects | 476.2 GiB in 135 projects |
| Unsupported Git state | 35 projects | 6 (interrupted clones, tool snapshot commits) |
| Not an independent checkout | 100 | 93 (53 submodules, 40 plain folders) |
| Conflicted or non-regular index | 6 | 0 |
| Deep clean past the listing limit | 6 offered nothing | 8 offer build output with a note |
| Private names in a Python environment | 6 | 0 |
| Recheck refused an offered review | 4 | 0 |

About 17 GiB of the gain is one project's `target` growing between sweeps. Fixed false alarms: empty `FETCH_HEAD` and stale `index.lock` (R6.13), shallow clones, `.git/modules`, tracked links and submodule entries (R6.15), nested independent repositories (R6.12), certifi's `cacert.pem` in `.venv` (R4.7b), self-ignoring tool caches (R4.15), the Deep clean listing limit (R6.14), size changing during a walk (R6.16) and the 4,096-item confirmation cap (R6.17). Real risks kept: tracked and staged files, `.env` and keys, databases, negated and personal rules, alternate data streams, links, nested repositories inside a project, interrupted clones. Seven new real-Git tests; 268 workspace tests passed, Clippy and fmt clean; actions, recommended, dependency, Cargo, Python, continuity, native desktop and output-sizes walks passed. `just library-sweep` repeats the sweep. Open for the owner: plain folders without Git and submodule checkouts stay inventory only.

### PA-I72 follow-up · Fewer gates, independent apply

The owner asked that very little block Clean or Deep clean, and that nothing after confirmation fail except a real risk. One project's run failed on its first item with "Boundary, contents or policy changed during apply" and skipped every other item: before each item the run re-inspected the whole project and compared the full report. Nothing in the project had changed. Now the project is inspected once per run and each item is checked on its own (R6.18). Pre-review gates narrowed: R6.19 to R6.22. A second read-only sweep found 28 GiB of generated folders still not offered by Clean (146 GiB before), mostly worktree, submodule and plain-folder projects that remain inventory only. One project's 180 GiB `target` was gone before the second sweep, so totals are not comparable to the first sweep; five projects gained between 0.7 and 11 GiB each. 271 workspace tests, Clippy, and eight walks passed. The app icon was regenerated from `assets/` with `cargo tauri icon`.

### PA-I72 · Simpler cleaning workflow

The owner asked for a plain model: a saved list of what Clean and Deep clean would delete, carried out on accept, with already-deleted items counted as done and the list remeasured afterwards (R6.23). The dialog now opens on the saved list without inspecting; accept runs one live check, then deletes item by item; an item no longer offered is reported alone. After the run the desktop remeasures both modes for the affected projects. Archive no longer refuses the Windows download marker stream (all 385 alternate-stream files found by the sweep had only `Zone.Identifier`; R6.24). The top bar no longer repeats the dialog's progress. Ran: 272 workspace tests (19 older tests rewritten from whole-run refusal to per-item reporting; one new test for the saved-list flow), Clippy, UI and app build into `target/pa81`, walks `--actions --recommended --dependency-cleanup --cargo-cleanup --python-cleanup --continuity --desktop --native --output-sizes --archive`. Risk: a saved list can show sizes that are out of date until the background measure finishes. Next gate: the owner's use of the new build.

### PA-I72 · Worktrees, submodules, plain folders; archive and delete

The owner set the meanings: Clean frees space but keeps logs and data, Deep clean keeps only what Git stores (and private files), without Git both are the same, and Archive is a Deep clean or Clean, a ZIP in the archive folder, then deleting the project folder. Clean and Deep clean now work on linked worktrees, submodules and folder projects without Git (R6.25). Archive gained the choice of clean before packing and deletion of the folder after the ZIP is verified (R6.26). Ran: 278 workspace tests (new: worktree, submodule and plain folder cleaning; archive with Clean and Deep clean and deletion; archive without deletion), Clippy, UI and app build into `target/pa81`, walks `--archive --individual --actions --recommended --dependency-cleanup --cargo-cleanup --python-cleanup --continuity --desktop --native --output-sizes --history --relink --retry-root`; the `--archive` walk now ends by archiving with Deep clean and deleting the fixture project. Not measured: the space this adds on the owner's library (estimated at about 7 GiB from the earlier sweep). Risk: archiving with deletion reads every remaining file three times; slow on very large projects. The Archives folder location and bundle layout are unchanged (a parallel thread reads them). Next gate: the owner's use of the new build.

### Archive section (owner request 2026-12-21)

The owner asked for a place to find archived projects, look inside them and search for a file, with ZIPs moved in and out of the archive folder by hand. A new Archive view in the library sidebar lists every ZIP under `Archives` (and legacy bundles), newest first; bundles Projectarium made carry their project's name. It browses folders inside a ZIP, filters one ZIP, searches file names across all ZIPs (every word must match, 500 results), previews the first 256 KB of a text file and saves a copy of one file through the native save dialog. The folder is walked again on every listing and when the window regains focus, so a ZIP moved out disappears and its saved list is deleted. Offline file lists: one JSON per ZIP in `ArchiveIndex` with paths, sizes and dates, about 118 bytes per entry; kept because it is cheap, not used to show ZIPs that have left the folder (owner accepted dropping them). Measured on a synthetic 40,000-entry ZIP (release): first listing 0.23 s (0.18 s of it the ZIP reader), memory 0.4 ms, search 4 ms, list file 4.7 MB. Reading every local header instead took 3.4 s, so sizes and dates come from one read of the central directory, checked against the ZIP reader in a unit test (ZIP64 and non-ASCII names). No schema migration, no new dependency, no change to archive creation or cleanup. Ran: 278 workspace tests, Clippy with warnings denied, fmt, UI and app build into `target/pa81`, all 13 walks from CLAUDE.md and the new `--shelf` walk. Not verified: online-only cloud ZIPs (listed without opening, no fixture), and the save dialog itself (the write is covered by a Rust test). [Scenarios](../features/archive_shelf.feature).

### PA-I72 · Archive that rarely fails; side-by-side totals; card marks

The owner's archive of an old repository failed with "Oversized, conflicting or unsafe member list". A Clean or Deep clean archive no longer pre-deletes and then packs a strict list: it packs what it can and leaves out and lists the rest (R6.27). `.git`, private files, packages, environments, caches and build folders never go into the ZIP; links, online-only and unreadable files, unsafe names and nested repositories are left out with a reason. Private files are copied to `private/` beside the ZIP when the folder is deleted (the Archive section thread was told and skips that folder). The folder is kept, and the dialog says so before confirming, when something left out would be lost; unpushed commits and stashes are pointed out and turn deletion off by default. The exact copy with Git history stays as a third choice (needed by Remove Redundant Checkout). Also: Clean and Deep clean totals side by side as soon as the review opens, with the extra Deep clean adds and its own items marked (R6.28); card state band and hover marks, shorter card text, Archive in the right-click menu (R6.29). Fixed on the way: a list remembered before a cleanup was shown afterwards; a brief lock on a folder being archived is retried. Ran: 279 workspace tests (new `archive_leaves_out_what_it_cannot_pack_and_explains`: 120,000-file `node_modules`, a junction, a nested repository with its own commit), Clippy with warnings denied, fmt, UI and app build into `target/pa82` (`target/pa81`'s app was running), all 13 walks. Not verified: the owner's failing repository itself (read-only check not run); the card marks' look in both themes. Feature files were left to the BDD thread. Next gate: the owner's use of the new build.

### PA-I72 · Archive follow-ups (folder in use, batch dialog, fewer rechecks)

Owner reports: an archive kept the folder with "being used by another process" while another archive deleted fine; "Project unavailable" after a successful archive; the batch queue was unpleasant; rechecks feel too frequent. Done: the move is retried for about ten seconds, then the programs holding files are named (Restart Manager) and "Delete folder" finishes once the folder still matches the ZIP (R6.30). The walk reproduced the error once right after the project's details were opened, so our own background checks can hold a folder briefly; the retry window covers them. The cause on the owner's project is not known; nothing was run on it. The list now moves to the next project when the selected one is gone. Batch archive is one two-pane dialog with per-project choices, sequential runs and per-item retry (R6.31). Rechecks: two self-caused triggers removed (R6.32); no measurement of the owner's running app was possible, as trigger counts live only in its memory. Ran: 282 workspace tests (new: folder in use then deleted; own cleanup marks settled; aside folder filter), Clippy, fmt, UI and app build into `target/pa82`, all 13 walks (the `--history` walk now drives the batch dialog: exact copy, skip, failure, retry). Next gate: the owner's use; if rechecks still feel frequent, the Indexing details counts at that moment.

### Release preparation 0.3.0 (2026-12-21)

The owner asked for a release review and for the good practices of the Iconarium release. Adopted: one workspace version with a script and a CI check, a pinned toolchain, a tag-driven workflow that ends in a draft release plus a dry run, a changelog, a license file, line-ending rules, a Start menu shortcut and an Installed apps entry. Not adopted: Tauri's NSIS bundle (its uninstaller offers to delete the data folder, which holds the archives) and the automatic updater (needs a signing key and network access).

Fixed on the way (PA-I73): ignored files left out of a Deep clean archive are recycled before the folder is deleted; a project that changes while packing is put back; commits on a detached HEAD count as unpushed; newer Cargo lock files are recognized; user actions wait for background checks (R6.33); uninstall retries a shortcut Windows holds open. zip 9.10, rusqlite 0.44 and refreshed lock files leave no known vulnerability in `cargo audit` or `npm audit`; `cargo audit` still warns about unmaintained `chrono` and `proc-macro-error` and an unsound `glib` on Linux.

Ran on Windows 11 build 26300 with Rust 1.97.0: fmt, Clippy with warnings denied, 287 workspace tests, the UI and app build into `target/pa81`, all 13 walks from CLAUDE.md and `--shelf`, the release build, the installer rehearsal, wizard, isolated first launch, three interrupted upgrades, and `--upgrade`, `--retained` (from the original 0.2.0 installer) and `--interrupted`. The first `--interrupted` runs failed about half the time with "Catalog busy" on restore; after R6.33 four in a row passed.

Not verified: the GitHub workflows (PA-I74), a clean Windows machine, code signing, online-only archives in the Archive section and its save dialog. The desktop has one dark theme, so there is no light theme to check. Next gate: push, green CI, one dry run of the Release workflow, then the tag.

## Projectarium signed updater

The Windows updater uses the existing custom installer and only checks from Settings. The release draft must include a matched signed installer and update manifest. See [updater release setup](../packaging/updater-release.md); public-key configuration, GitHub secret setup, and installed end-to-end upgrade are separate gates.

### PA-I72 · Archive ZIP names (owner request 2026-12-22)

The owner wants archive ZIPs named for long-term storage, as `YYYYMMDD-<project>.zip` (for example `20261222-projectarium.zip`), on the outer ZIP. New archives use that name inside their `archive-<id>` folder (R6.33); the receipt records it, and every reader (restore, verify, Remove Redundant Checkout, the Archive section) now takes the name from the receipt instead of assuming `project.zip`, so earlier archives keep working. Ran: 292 workspace tests (new: naming rules, a same-day second archive named `-2`; the legacy `project.zip` test and the Archive section test cover both layouts), Clippy, fmt, UI and app build into `target/pa81`, all 13 walks. Not in 0.3.1; ships in the next release. Moving only the ZIP leaves the bundle's `private/` files and receipt in the archive folder.

### PA-I72 · Renaming earlier archives (owner request 2026-12-23)

The owner asked to rename the archives already on this PC to the new names. The app now does it once at startup (R6.34), dating each ZIP by when it was archived, not by today; ZIP bytes, manifest and checksum are untouched, so verify and restore still pass. A read-only listing of the owner's archive folder found six bundles, all `project.zip`; nothing was renamed by hand. 0.3.1 looks for `project.zip`, so after the rename it lists those archives as incomplete in history and cannot restore them, while its Archive section still shows and searches them as plain ZIPs. Ran: 293 workspace tests (new `older_archives_take_the_dated_name_once`: two same-day archives, a rename stopped halfway, an already-new one, then verify, restore, the Archive section and a second run), Clippy, UI and app build into `target/pa81`, all 13 walks. Not verified: the rename on the owner's own archives, which happens when they first start the new build.
