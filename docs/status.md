---
type: status
---
# Projectarium status

M1–M5 are integrated on Windows. Verified ZIP and restore are available for supported projects. See [run instructions](../README.md) and the latest fixture results below. Desktop file quarantine and whole-checkout quarantine each require separate confirmation. CLI and MCP remain read-only. See [PA-5.1](#pa-51-recoverable-checkout-removal).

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

No physical disk exhaustion, process kill, file over 4 GiB, release build, Windows installer, Linux or remote CI verification. Interrupted state was simulated. Private local storage is trusted. Checksums cover bytes, not permissions or timestamps. Historical object path hints can miss LFS dependencies. See PA-I08. Do not infer permission to remove the original. Any M5 work requires a separate decision.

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

[Acceptance scenarios](../features/removal.feature) · [User and recovery guide](../README.md#retire-one-redundant-checkout)

- Git evidence requires an independent survivor. Every source object must be reachable from the survivor's own branches or tags. History fixtures rejected stash, detached HEAD, ignored and staged changes, tracking-only tips, unreachable objects and different commits with the same tree. A local throwaway bare repository seeded the independent clones. No transport or remote verification during review.
- Windows quarantine uses one non-replacing directory rename. Protection includes configured roots, a subtree marker veto, an authenticated recovery journal, an intact catalog key and pinned backup files. A final membership check supplements content hashes. A directory handle alone cannot stop child writes. Quarantine keeps the bytes on disk.
- The desktop requires an explicit survivor and a one-use typed phrase valid for five minutes. The complete matching ZIP must pass fresh test extraction. A separate history confirmation returns the folder to a vacant original path. The first immediate recovery encountered a watcher lock. PA-I13 records the bounded lock wait and successful retest.
- Windows disposable fixtures only. cargo test --offline --locked -p catalog --test removal passed all 10 integration tests in 41.03 s including catalog reopen, approval replay, key replacement, tampered receipt, altered quarantine contents, corrupted ZIP, root and survivor drift and occupied recovery destination. Original hashes and directory identity were preserved after recovery. Gherkin defines expectations. Rust and the desktop walkthrough provide executable coverage.

Windows 11 build 26300, offline just verify passed. The workspace run passed 116 Rust tests before the final key guard and added regression, followed by the 10-test focused run above. Formatting and workspace Clippy with warnings denied passed again. The desktop rebuilt with the guard. Actual WebView2 and CLI verified full ZIP creation, explicit survivor selection, wrong phrase disabled, quarantine, immediate history recovery and exact tree hashes and IDs. Native picker, Explorer, cleanup, archive restore, observations and settings restart also passed. The 1,000-folder benchmark read 1,000 / 0 / 1 READMEs in 1.453 / 1.086 / 1.167 seconds for cold / warm / edited scans. Local query p95 was 43.44 ms across 100 searches.

Limits include trusted local catalog storage, exclusive use during a move and the archive limits in PA-I08. No live roots, external remote, second physical volume, process kill, Linux, installer, upgrade, signing or release verification. No purge or automatic expiry of quarantined data. The next gate is PA-5.2 Windows packaging and upgrade recovery, including key and journal persistence.

## PA-5.2 kickoff

Windows installer, installed preview and recovery across a version change. Use disposable fixtures only. See the contract.

## PA-5.2 Windows installer and recovery

Windows 11 build 26300, x64 MSVC release builds, NSIS 3.13. [Setup and recovery instructions](../README.md#install-or-upgrade-on-windows-x64). The baseline is synthetic. Both versions use this source and the same catalog schema. All test installs, browser profiles, catalogs and project inputs were disposable.

- Offline just test passed formatting, workspace Clippy and 118 Rust tests. All 11 checkout integration tests passed, including independent ZIP restore when the original key is missing and successful recovery when it returns.
- The NSIS installer and uninstaller checks passed for a Unicode path with spaces, both binary hashes, occupied and unrelated targets, junction ancestor, altered executable, both executable locks, unknown files, upgrade, downgrade refusal and preservation of unrelated data during uninstall. The English native wizard installed both matching binaries in a separately verified disposable destination.
- Installed desktop and CLI passed preview, saved preferences, full archive, explicit quarantine and app shutdown on 0.1.0. Upgrade to 0.2.0 retained the configuration, original key, checkout receipt, archive receipt, manifest, ZIP and both checkout trees. Actual WebView2 settings, a separate ZIP restore, explicit original recovery and CLI IDs passed. Source tree hashes matched after recovery.
- No signing, release publication, real user catalog, default profile install, physical power interruption, Linux test or historical schema migration. The installer is file-only. It leaves registry, shortcuts and automatic updates out of scope. PA-I15 tracks remaining distribution work.

Final just installer-check passed end to end with Cargo offline. The entire closed catalog tree matched immediately before and after setup, before the candidate first opened it. The unsigned 0.2.0 x64 installer was 3,547,515 bytes. SHA-256 for this run was 3778da57608033011fce32b5b62669c9baed49aa7efee475e3c64f86564356b0. Rebuilds can have different checksums.

## PA-5.3 kickoff

The original PA-5.2 setup checksum matches the recorded result. SignTool is installed. No usable Windows code-signing certificate or local Windows Sandbox executable was detected.

## PA-5.3 Release hardening

**Local checks passed. Distribution remains blocked on PA-I15.** Windows 11 build 26300, x64 MSVC, Git 2.41.0.windows.1, NSIS 3.13. Only disposable data and installations were exercised. See [release checks](../README.md#qualify-a-windows-candidate).

- Cargo offline just test passed formatting, Clippy and 118 Rust tests. Just release-check passed against the retained 0.2.0 installer identified above. Both WebView2 and CLI verified intact preferences, library IDs, key, receipts, quarantine and original file hashes, a separate ZIP restore and confirmed checkout recovery. The native wizard passed. The separate installer.mjs run also passed lock, replacement, unrelated data and uninstall checks.
- Test-only setup processes exited abruptly during backup, publication and pre-cleanup. Each partial folder survived retry and uninstall refusal unchanged. A fresh directory worked in all cases. The mid-publication case also exercised recovery through the installed UI with real disposable Git clones. No physical power cut or filesystem fault was simulated.
- All nine signing refusal fixtures passed. Missing configuration stopped the signed build. The real unsigned setup was rejected, and a verification-only NSIS hook refused an unsigned uninstaller. No actual publisher signature, trusted timestamp service, trust-store modification or publication. The positive signing path remains unverified.
- Fresh isolated first launch on this development host passed with PowerShell 7.7 and again from the extracted kit with Windows PowerShell 5.1. Windows Sandbox and a clean Windows VM were unavailable. No claim of clean-machine compatibility. No real projects or permanent deletion.
- Recorded unsigned 0.2.1 setup SHA-256 a89c5032c1fdf11f35ea0ba241f4fb5c4d5e5b20d8c316466699c93dd9d58a55. Windows-check ZIP SHA-256 01e51a3e0dc2738f040405097fe55e305071e5fbcd5c82616beade0743ddf6dd. Rebuilds can differ.

## PA-6.1 kickoff

Improve library navigation, age and duplicate comparison with current evidence. Verify with disposable Git projects and the native UI. Signing deferred.
