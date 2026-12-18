# Projectarium

Search local development projects from a Windows desktop or a JSON CLI. Scans, assessments, previews and all CLI operations leave project files untouched. The Windows desktop can permanently delete selected, verified generated output after confirmation and fresh checks. You can also create a verified ZIP and restore a separate copy. The desktop can also quarantine a redundant Git checkout after verifying a surviving copy and a complete ZIP. Permanent project deletion and remote sync remain disabled.

## Install or upgrade on Windows x64

The unsigned local build requires Git for Windows on PATH and the WebView2 runtime. Setup works offline and requests no elevation. It installs no runtime, registry entry, shortcut or automatic updater.

1. Close Projectarium, including CLI and MCP sessions. Back up the **entire** private catalog while closed, normally `%LOCALAPPDATA%\com.echozed.projectarium`, or the absolute directory selected by `PROJECTARIUM_HOME`. Keep the backup private. Include browser data if you use a separate WebView2 profile.
2. Run `Projectarium-0.2.1-x64-setup.exe`. Choose the existing program directory for an upgrade, or an empty local program directory for a fresh install. The default is `%LOCALAPPDATA%\Programs\Projectarium`. Keep the program folder separate from projects and catalog data.
3. Open `projectarium-desktop.exe` from that folder. The adjacent `projectarium.exe` provides the CLI and MCP server. Check root settings, Archive history and Checkout history before taking any action. No pending approval survives a restart.
4. To uninstall, close the app and run `Uninstall.exe` in its folder. It removes the known installed files. The catalog, archives and quarantined work remain. Reinstall and use the same home and profile to see them again.

Only a clean installation or an intact supported setup folder qualifies for installation. Unexpected files, altered executables, locks and downgrades block upgrades. Close the app and retry after checking the folder. If setup was interrupted, preserve the old directory including .projectarium-setup. Never launch a partial installation or manually combine its files. Setup and uninstall refuse the incomplete folder. Install to a fresh empty folder and use the existing catalog. File replacement is staged but a power failure can interrupt it.

**Recovery after an upgrade.** Keep `origin.key` together with the original receipts and checkout folders. If the key is missing, checkout history cannot authenticate the moves. Close the app and restore the original key from the matching private backup. A replacement key cannot unlock earlier moves. Until then use **Archive history → Restore a copy** for a separate verified copy. See [checkout recovery](#retire-one-redundant-checkout) for the original location requirements. Moving a catalog or changing drives is outside this upgrade procedure.

## Build on Windows

Use a recent stable Rust MSVC toolchain, Visual Studio C++ build tools, Git on PATH, WebView2, Node 24 with npm, PowerShell 7 and just. From the checkout run

```powershell
just setup
just build
.\target\debug\projectarium-desktop.exe
```

For normal desktop development, install the Tauri 2 Cargo CLI and run `just dev` after `just setup`. It starts Vite on loopback port 1420 and launches Tauri with live reload. Use a new absolute `PROJECTARIUM_HOME` and disposable roots for development tests.

Choose **Add a root** or **Add root** and select a directory below a drive root. The native picker opens immediately. New roots discover Git repositories by default. Selecting a known root keeps its settings. To also find standalone folder projects or nested repositories, select the root, open **Root settings**, and choose **Save and refresh**. Ignored reference clones stay hidden. Select a sidebar root for a scoped refresh, retry or Forget Root. Forgetting changes only the catalog. Ctrl+F focuses search. Ctrl+B toggles filters. Use S, M or L in the header to resize project tiles and the right panel button to toggle details. Use the checkboxes in the grid or comparison list to select projects. Select a result to read its bounded local preview and open the verified folder in Explorer.

### Include one folder as a project

Choose **Add project** on the welcome screen or under **Locations**. If a completed scan found no projects, choose **Add project** in the empty results to start in that root. Pick the exact folder, such as a collection of drawings or spreadsheets. No Git repository, README or marker is required. Projectarium remembers the choice in its catalog. It lists that folder as **Single project** and does not discover child projects through it.

Search by folder name or root README. **Older projects** includes dates from artwork and documents in the folder tree. These are limited file timestamps. Search never indexes their contents. A confirmed full archive includes supported subfolders. A nested repository or unsafe path can block the archive. Cleanup and checkout removal are unavailable for individual folders. A selection containing one can be queued for archive.

Use **Forget project** to remove the individual listing. Files stay in place. If a parent root also discovers the project, it remains visible through that root. To change the same folder between a scan root and a single project, forget its current entry first. Use **Add root** for Git checkouts.

### Copy or open a folder

Right-click a project, duplicate row or sidebar location, or focus it and press **Shift+F10**. Choose **Copy folder path** or **Open in Explorer**. Copy works for a saved offline location. Explorer requires a current, verified folder. Press **Esc** to dismiss the menu.

### Relink a moved project

For a renamed or moved individual project, select the original entry under **Locations**, choose **Relink**, and pick its new folder. Review the previous and proposed locations. **Relink project** updates the catalog and refreshes that project. Cancel leaves the old entry intact.

The folder must retain its filesystem identity on the same volume. A copy, cross-volume move, replacement, Git checkout, linked path or excluded location cannot take over the old entry. For a different identity, use **Add project** to create a new registration and forget the old one separately if appropriate. Relinking never moves files. A review expires after five minutes and cannot be reused.

Run `just relink-check` for the native relink, npm and Cargo folder workflows. With Windows Python 3.13 available as `python`, run `just python-check` for a temporary environment created without pip. Run `just individual-check` on Windows to exercise the picker, archive, restore, restart, CLI and forget with disposable data.

## CLI

```powershell
$pa = '.\target\debug\projectarium.exe'
& $pa --help
& $pa add 'D:\Example Library' --folders --nested
& $pa add-project 'D:\Designs\Illustrations'
& $pa scan
& $pa roots
& $pa search 'lunar'
& $pa search --license MIT --since 1704067200
& $pa scan --force
```

Use the returned candidate ID with detail and the root ID with forget or scan. Check each scan outcome before relying on results. Dates filter the locally available HEAD commit in inclusive Unix seconds. File timestamps and first discovery do not establish human activity. Name and path substrings take precedence over README token prefixes. The preview renders limited Markdown as text without active links, scripts or image loads.

The desktop and CLI share roots.json and catalog.sqlite under %LOCALAPPDATA%/com.echozed.projectarium. PROJECTARIUM_HOME overrides that location for isolated runs. Use an absolute, private directory separate from scan roots. The index includes readable local text and paths. To rebuild, close the app and preserve roots.json and all archive and quarantine directories separately from the SQLite cache. Folder identity changes require reviewing and re-adding the root.

Startup, watched changes, manual refresh and periodic reconciliation use metadata shortcuts. Force refresh rereads bounded documents even if size and modification time were preserved. Discovery skips links and common generated trees. Child Git discovery is bounded to six levels and 1,024 directories per checkout. License labels require supported explicit SPDX declarations. Unrecognized text stays unrecognized.

## Assess activity and inspect possible cleanup

The desktop opens with **All projects**. Background checks start automatically after a scan. **Older projects** filters for dated projects with no observed source writes or local commits in the chosen period, oldest first. Select it again to clear. When no older projects match, **Clear age filter** keeps the search and location. Missing dates do not qualify a project as old.

Choose **Check output sizes** to rank the current results by the apparent size of recognized build folders. Use **Older projects** first to focus on old work. The check runs on demand and can be canceled. **Largest first ×** returns to the previous ordering. Unknown sizes sort last. A large folder can include tracked files, and apparent size can differ from allocated disk space.

Cleanup shows the selected total and whether items will be permanently deleted or moved to quarantine. If output changes, choose **Recheck output** to see the new review. Folders you unchecked stay unchecked. A tracked file can be investigated with **Open containing folder**.

Follow a shared-origin notice in **Observations** to compare the matching copies. Possible changes come first. Check the keeper label, paths and dates together. The first copy opens in the details pane for review with no projects checked. If removal is blocked by a commit missing from the keeper, choose **Open original folder** to investigate without leaving the comparison.

The lower-left **Settings** gear opens Project settings. Choose the inactivity threshold in calendar months (1–120, default 6) and how many projects to check concurrently (1–3, default 3). These preferences stay in your desktop WebView profile. The threshold affects activity classification and the optional filter. It never narrows discovery. You can search while the checks run. Filter to **Dormant or low activity** for the oldest known signals first. **Possible local changes** highlights staged, possible unstaged and untracked work. Check the coverage count and review unchecked or unknown projects separately. Pause stops scheduling new checks. Resume keeps completed checks for the current scan. Changing the window or refreshing clears assessments. Dates may reflect copies or builds. The unstaged badge compares size and mtime against the Git index, so it can miss preserved-timestamp edits and flag a copy. Staged, untracked and ignored evidence is separate.

The default window covers six UTC calendar months. For complete history without recent commits, zero observed recent paths gives Dormant, one to three gives Low and four or more gives Active. Recent reachable commits or incomplete history call for Review. Incomplete path coverage gives Unknown. Folder projects have limited metadata-only evidence. None of these labels indicates safety.

Choose **Review cleanup…** to see verified Python environments, Node dependencies and Cargo build output. Verified artifacts start checked. Clear anything you want to keep. **Squeaky Clean** adds ignored file evidence and separately identifies blocked reference checkouts. Use the selection toolbar for multiple projects. The inspector actions always apply to the displayed project. Warnings and eligible choices appear together. Expand **Details** for Git evidence, rules and protected paths. The desktop selection expires after five minutes. Sizes are apparent bytes. Shared files, ownership and actual disk recovery cannot be inferred from this report.

The same reports are available as JSON. Use a checkout ID from the candidate field of a search result.

```powershell
& $pa assess $checkoutId --months 6
& $pa preview artifacts $checkoutId
& $pa preview squeaky $checkoutId $otherCheckoutId
```

Each request checks the live catalog location. A stale or unavailable checkout needs a refresh. Activity caps the walk and history at 100,000 entries each. Preview stops at 100,000 entries, 128 levels, 5,000 reported items or 2 MiB of report text per project. An incomplete preview can return a blocker without a path list. Reports contain local paths and rules. Keep them private.

## Clean verified build output

To prevent Projectarium from deleting output or moving files, put an empty `.projectarium-keep` file in the project or a parent folder. Its presence blocks cleanup and quarantine beneath it, even after a review. Projectarium never manages this marker. It does not block inventory or a full archive copy, and it cannot protect against other tools.

Choose **Review cleanup…** for build output. Choose **Squeaky Clean…** inside the review for a fresh inspection that also considers ignored files. Warnings appear above the choices. Expand **Details** for exclusions, the destination and Git evidence. Independent Git checkouts and catalog storage must be on the same local fixed NTFS volume, with storage outside all roots.

- **Build artifacts** can offer validated Cargo metadata and empty build locks, plus a whole top-level `target`, `node_modules`, `venv` or `.venv` folder when its local ignore rule, manager layout, ownership and contents pass inspection. A verified folder is one choice. Permanent cleanup also deletes edits inside recognized dependencies. Custom packages, unknown files, tracked descendants, links and shared environments can block the entire folder. See [supported layouts](docs/detections.md#dependency-folder-cleanup).
- **Squeaky Clean** additionally considers `scratch.tmp`, `generated.tmp`, `build.log` and `compiler.log` with a verified repository-local ignore rule. An ignored folder containing only verified scratch output appears as one choice. Mixed folders stay intact. A name or ignore rule cannot establish that a file is disposable. Personal excludes, reference checkouts, tracked paths and unknowns stay in place.

**Do I need to commit or push first?** Ordinary build cleanup and full archives work before the first commit when Projectarium can verify the local repository. Staged files stay protected. An archive preserves both staged contents and later local edits. Unexpected objects or damaged history can block verification. Squeaky Clean still needs a local commit. No push is required.

**Delete permanently** removes the checked build outputs without a retained copy or Recycle Bin. This cannot be undone. Clear any item first or close the review to cancel. For a recoverable move, choose **Details → Move to quarantine instead** before confirming. Squeaky Clean always uses quarantine. If there are warnings or exclusions, or you use Squeaky Clean, choose **Review selection** and enter the displayed code or phrase. Ignored scratch files and folders require manual selection.

Close editors and build tools first. Projectarium rechecks up to 128 selected items per operation and stops at the first failure. An interruption can leave a partially deleted folder. The receipt shows completed items, failures, logical bytes deleted, estimated NTFS allocation reclaimed and the separate change in available space on the drive. Other applications and filesystem overhead can affect free space. Expand **Receipt and disk space** for details. Permanent cleanup keeps only a log under `cleanup-<operation-id>/receipt.jsonl` in catalog storage. Existing quarantines are untouched.

**Quarantine frees no disk space.** Moved files remain in `quarantine-<operation-id>` under the catalog home. Keep the folder and `receipt.jsonl` together. The first line records planned mappings. Check individual results and both locations after interruption. For manual recovery, verify the original location is still safe and vacant before moving a quarantined file back. Never overwrite new work. There is no built-in restore or purge.

## Create and restore a verified archive

Select a project and choose **Archive…** in the details panel. This reads the entire project, including ignored and private files and supported Git metadata. Review the destination and retained paths. Every file is included by default. Only eligible ignored build artifacts can be omitted, and only by checking their individual paths. Choose **Create and verify ZIP** within five minutes. Nothing is cleaned first.

**The ZIP is unencrypted.** Keep the catalog home private. An archive may contain credentials, local configuration and repository history. Reserve space for the ZIP and an extracted copy. Each successful operation creates `Archives/archive-<id>` under the catalog home with `project.zip`, `manifest.json` and `receipt.json`. Keep these together. Settings shows the managed archive location, normally `%LOCALAPPDATA%\com.echozed.projectarium\Archives`. It is created only after you approve the first archive. Older bundles remain in their original locations and are included in history and verification. There is no relocation control. Checksums detect corruption. They do not authenticate an untrusted bundle or protect against a person changing all three files.

Use **Archive history** to search by project or path. Check the original location and date to distinguish copies. **Open archive folder** rechecks the ZIP and opens its folder without extracting it.

The clock button in the toolbar opens **Cleanup history**. Search by project or path to see the original and quarantine locations of completed moves. Open a verified moved folder directly or open the containing folder for a file. Older receipts without an object identity show paths only. Keep the catalog home and its receipts private.

Open **Archive history** and choose **Restore a copy**. Confirm to verify the ZIP and extract into a fresh `restore-<id>` inside its bundle. Existing projects and earlier copies stay untouched. Review restored files before using them. The app keeps these copies until you manage them yourself. Catalog storage is excluded from discovery. Keep the original and use a separate backup for protection against disk failure.

Cancellation is cooperative. A failed or interrupted operation may leave private staging files. History flags incomplete bundles and staging directories. Leave them separate from verified copies and retry from the original or a verified bundle. A restore checks the ZIP hash and every retained path even when a receipt exists.

This release supports standalone folder projects and independent, self-contained Git checkouts on local fixed NTFS. It refuses unsupported dependencies, locks, links, shared paths and unsafe member names. The limit is 100,000 entries, 128 levels and a 64 MiB manifest. Recovery covers file bytes, empty directories and supported Git state. It does not reproduce timestamps, NTFS permissions or other filesystem metadata. There is no external ZIP import or automatic original removal.

## Retire one redundant checkout

**Quarantine keeps the entire checkout on disk.** It removes a duplicate from your working folders without freeing space. Keep a separate backup against disk failure. Stop editors, build tools and Git operations first. Live checks cannot freeze concurrent writes.

1. Select the copy you want to retire. Use **Archive…** to create and verify a full ZIP with no omissions.
2. Choose **Review checkout removal…** on a matching project. Select the separate checkout to keep, then **Review quarantine**. Both copies must be clean, independent and self-contained. The selected folder must be below a configured root on the same fixed NTFS volume as the catalog.
3. Check the source, survivor, archive and quarantine paths. Type the displayed phrase and choose **Move entire checkout to quarantine**. Each review lasts five minutes and allows one attempt. The app repeats the Git checks and ZIP test extraction before moving anything.

A common origin only identifies candidates. Local branches, tags, HEAD, file bytes and reachable objects must support the match. Extra files (even ignored ones), stashes, unique history, linked worktrees, nested roots, protection markers and incomplete evidence block the move. Even line-ending conversions can block a match. Verification supports tracked files up to 32 MiB each and at most 500,000 Git objects per checkout. Projectarium never contacts the remote.

To undo, open **Checkout history** (clock icon), choose **Review recovery**, then **Recover to original folder**. Keep the configured root and original parent intact. Recovery checks the journal, folder identity and contents, and refuses to replace anything at the old path.

If interrupted, check history before retrying. Preserve the private catalog home including `origin.key`, `checkout-<id>/receipt.json`, its `project` folder and the separate archive bundle. If history is unavailable, a replacement occupies the old path or verification fails, leave both locations intact. Use **Archive history** → **Restore a copy** to inspect the verified backup separately.

## Build and verify the installer

Run `just setup` once. Use the Windows x64 MSVC Rust toolchain and Unicode NSIS 3 with `makensis.exe` on PATH or in the Tauri NSIS cache.

- `just package` builds the optimized desktop, CLI and installer in `target/packages` with a SHA-256 sidecar. Compare with `Get-FileHash` to detect corruption. A local checksum cannot authenticate a publisher.
- `just installer-check` builds a synthetic 0.1.0 baseline and 0.2.1 candidate from the same source. It exercises the installers, English wizard, CLI and WebView2 recovery on disposable data. Use an unlocked interactive Windows desktop. The baseline is for testing only. This checks in-place binary replacement and same-schema persistence. A historical release and future data migrations need their own compatibility tests.

### Qualify a Windows candidate

Run `just release-check` on an interactive Windows desktop with PowerShell 7.4 or newer. Keep the original PA-5.2 installer and checksum in `target/packages` as `Projectarium-0.2.0-x64-setup.exe` and the adjacent `.sha256`. The test checks the recorded hashes in verification/retained.mjs. Rebuilding the baseline cannot substitute for retaining that artifact. The check runs local signing refusals, wizard and isolated first launch, three interrupted upgrades, and both normal and interrupted recovery using the installed application. The interruption builds in `target/fault-fixtures` are deliberately broken test tools. Never distribute them.

**Signing is opt-in.** The unsigned local build cannot pass the publisher check. On the authorized signing machine, use PowerShell 7.4+, x64 Windows SDK SignTool and a trusted code-signing certificate with its private key in CurrentUser/My. Set `PROJECTARIUM_SIGNER` to its exact 40-hex thumbprint and `PROJECTARIUM_TIMESTAMP` to the approved HTTPS RFC 3161 service. Run `just package-signed`. This command contacts the timestamp service and can use Windows trust services. It requires SHA-256 signatures and timestamps for the desktop, CLI, uninstaller and installer, then installs a disposable copy and verifies the delivered executables. Use only the completed output with its checksum under the unique target/signing-* directory. Discard failed outputs. There is no publishing step.

**Clean-machine check.** Run `just qualification-kit` after building the local candidate. For a completed signed build run `pwsh -File packaging/qualification-kit.ps1 -Setup <signed-setup-path>` instead. Transfer the resulting Windows-check ZIP to a disposable Windows x64 VM with WebView2 and Git for Windows on PATH. Verify the ZIP against the independently recorded hash, disconnect networking, extract it and follow README.txt as a standard user. Record the VM image and script output. A clean profile on the development host alone cannot establish clean-machine compatibility.

## Verify

- Run `just test` for formatting, Clippy and Rust tests, or `just core` for portable packages.
- Run `just evidence` for the activity, preview and service tests.
- Run `just walk` for the CLI and `just ui-check` for the actual Tauri WebView2 and CLI together.
- Run `just action-check` to exercise both confirmation flows against disposable Windows fixtures.
- Run `just history-check` for mixed queue results, restart, search and verified Explorer navigation on disposable Windows projects.
- Run `just archive-check` for the disposable native ZIP and restore walkthrough.
- Run `just removal-check` for a disposable desktop quarantine and recovery with CLI identity and file hash checks.
- Run `just verify` for the full Windows suite including the native picker, Explorer and benchmark. Use an unlocked English Windows desktop. The test opens its own local WebView2 debugging port and isolated temporary profile and closes its fixture Explorer view.
- See [status](docs/status.md) for measured results, limits and the next gate.

## Find related projects and local work

Open the desktop with `just dev`. Startup, root changes and refresh run scans in the background. Browse the last catalog while it updates. Choose a notice to narrow the list, compare paths, file write dates and commit dates, and inspect each checkout. Pause background checks if needed. A missing observation means unchecked. Review cleanup and ZIP creation separately. See [rules and detections](docs/detections.md).

### Read-only commands

Use an existing catalog. Substitute IDs from `projectarium roots`, search or archive history. These commands leave projects and approvals untouched.

```text
projectarium observations [ROOT_ID]
projectarium archive-summary CHECKOUT_ID
projectarium archives
projectarium verify-archive ARCHIVE_ID
projectarium mcp --root ROOT_ID [--root ANOTHER_ROOT_ID]
```

Observations use six months. Compare equal nonempty origin fingerprints within one catalog. Archive summary reads and hashes source content. Verification compares ZIP bytes with the receipt checksum, without extraction.

For a local MCP client, set the executable to the built projectarium CLI and pass `mcp`, `--root` and each approved root ID as separate arguments, repeating the flag for additional roots. Use stdio. The five tools are `inventory`, `search` (folder names), `summary`, `observe` and `archive_summary` (counts only). Project names are untrusted. Share only roots whose names and metadata the client may receive. MCP cannot rescan, approve, change files, create archives or restore them.

Run `just observations-check` for the five-copy Windows walkthrough.

## Review older projects and duplicates

Open **Older projects** in the sidebar. The list shows how long ago the most recent signal occurred, its date and whether it came from a file write, commit or limited folder estimate. Use the month button to change the threshold. Dates can reflect a copy. A project can be old and still contain work worth preserving.

Open **Duplicates** to compare checked copies by shared Git origin. The sidebar counts checkouts, not extra copies you can discard. Search, root and license narrow the results before grouping. Two matching checkouts are required. Choose **Older only** to narrow those groups while keeping the full group size visible. A count on a grid tile or older project opens that group's comparison.

Check one row, use **Select group** or **Select shown**, or use **Select all** across current results. Review cleanup or start the archive queue from the selection bar. Open an individual checkout for its separate removal review. No copy is automatically chosen for removal. **All projects** returns to the full library and clears the selection.

### Designate a keeper

Choose **Keep** next to an independent checkout in **Duplicates**, check the full path and confirm. The star persists across restarts. Selecting another copy lets you review the change. Click **Keeper** to clear it. Group and select-all actions skip keepers. You can still select one manually for cleanup or archive. Whole-checkout removal requires the saved keeper as the survivor and still runs every safety check. Use the separate `.projectarium-keep` marker to block build cleanup and quarantine too.

Keep the private `Keepers/keepers.json` and `origin.key` with your catalog backup. A damaged preference file blocks retirement. Removing the entire Keepers directory loses this preference.

### Find projects without commits

**Root settings → Include standalone folder projects → Save and refresh** enables README.md discovery. At the selected root and its immediate children it also recognizes common manifests, paired Eclipse markers and Python project layouts. See [detection rules](docs/detections.md). These additional checks also apply to existing roots with folder detection enabled.

**Older projects** uses dates strictly earlier than the threshold. A repository without commits can qualify by its observed source dates. If there are no such dates after a complete check, a folder estimate may appear. Review the contents before archiving. A freshly initialized repository without an index, refs or objects can be archived in full after verification.

### Read the storage receipt

Immediately after a cleanup or archive, compare the logical bytes deleted, moved or added with the before and after free space on the Windows catalog drive. Other applications can change these readings. Same-volume quarantine retains files and archiving retains the source, so neither operation reclaims space.

Run `just triage-check` for the grouping tests and disposable desktop walkthrough.

## Work through a large collection

The right pane lists observations above the project details. Collapse the list for more reading space. Observations are ranked by priority. Switch to **Most projects** to sort by how many projects a finding affects. Expand a finding to compare locations, work and dates. Quiet projects can also have local changes.

- **Select all** takes the current matches, excluding stale rows and designated keepers. Later results stay unchecked. Changing the filter, root or activity window clears selection. A background refresh keeps unchanged, visible selections and reports how many left. Stale, moved and replaced projects drop out. Use **Retry** beside an offline location to recheck just that root without changing views.
- **Review cleanup** shows the exact paths. Review up to 32 projects at once. After confirming a group, use **Review next** on the receipt to continue without selecting the remaining projects again. Each group gets a fresh review and confirmation. Projects with declined or failed items stay checked for separate review. Refresh invalidates an open approval. The review preselects verified build items. Selecting projects alone changes no files.
- **Archive** opens a queue of separate ZIP reviews. Create and verify, skip, or end the queue. Check the summary for receipts and failure reasons. Choose **Review again** beside a failure to approve a fresh draft for just that project. Escape leaves the review without approving it. Dismissing the summary ends queue retry. No decision carries over to the next project.

Run `just scale` on Windows for the disposable Git accuracy benchmark and native desktop workflow. Use `just git-calls`, `just git-scale` or `just desktop-scale` to run one part. Run `just verify` for the existing regression suite.
