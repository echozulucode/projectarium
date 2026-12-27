---
type: requirements
---
# Indexing rules

These are the rules Projectarium follows to decide what is a project, what is read, what counts as build output, and what a Clean or Deep clean review may offer. Each rule has an ID, its current state, and where it is enforced. [Indexing process](indexing.md) covers when the stages run. [Rules and detections](detections.md) covers observations and duplicates.

States: **done** means implemented and tested. **Gap** means a known weakness with a planned answer. **Decision** means the owner must choose before work starts.

Rules version (`catalog::RULES`) is **5**. Raising it makes the next start rescan every root once.

## 1. What is read

| ID | Rule | State |
| --- | --- | --- |
| R1.1 | Indexing is read-only. It reads folder names and types, file metadata, root README and license text up to a fixed limit, and local Git state through read-only Git commands (such as `rev-parse`, `ls-files` and `check-ignore --no-index`). | done |
| R1.2 | No network, package install, build, or repository code. `next.config.*`, `package.json` scripts and similar files are never run. Only `package.json` is read, to look for a `next` dependency. | done |
| R1.3 | Links, junctions and cloud placeholders (OneDrive "files on demand") are never followed or opened. Opening a placeholder would download it. | done |
| R1.4 | Protected locations are never walked: Windows system folders, user profile shell folders that hold personal data, and synced storage (inventory only). | done |
| R1.5 | Archive contents (ZIP and other) are never read. | done |

## 2. What is a project

| ID | Rule | State |
| --- | --- | --- |
| R2.1 | A folder with a valid `.git` folder or `.git` file (`gitdir:` pointer, with `commondir` for linked worktrees) is a Git project. A bare repository (`HEAD`, `objects`, `refs`) is listed as bare. A broken or unsafe pointer leaves that folder out and counts it as skipped, not as a warning. | done |
| R2.2 | Inside a Git project, nested repositories and submodules are found with one `git check-ignore` pass per folder level, up to 6 levels and 1,024 folders. Ignored folders are not entered. | done |
| R2.3 | Submodules are listed under their repository and hidden from the main list unless Filters › Show submodules is on. | done |
| R2.4 | Outside Git, a folder is a **folder project** when it has a `README.md`. At the selected location and its direct children, `Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`, Eclipse `.project` with `.classpath`, or Python scripts with `requirements.txt` or documentation also count. | done |
| R2.5 | Below a folder project, only Git repositories are projects. README files deeper inside never create more projects. This also holds when the selected location is itself a folder project. | done (rules 4) |
| R2.6 | A dot-prefixed child folder and its descendants are excluded from automatic folder project matching. Git repositories remain discoverable inside. An explicitly selected dot-prefixed root is still eligible. | done (rules 5) |
| R2.7 | An agent skill (a folder with `SKILL.md`, per the [Agent Skills specification](https://agentskills.io/specification)) and its descendants are skipped for folder project matching. Git repositories remain discoverable inside. | done (rules 5) |
| R2.8 | Tool-generated package folders are never projects and are not entered: Unity `Library` beside `ProjectSettings/ProjectVersion.txt`, any `PackageCache`, Python environments (`pyvenv.cfg`) and conda environments (`conda-meta/history`). | done (rules 2) |
| R2.9 | Outside Git, the walk does not enter dependency, build or documentation folders by name: `node_modules`, `vendor`, `target`, `build`, `dist`, `out`, `.next`, `.venv`, `venv`, `__pycache__`, `.cache`, `.gradle`, `.idea`, `.vs`, `coverage`, `docs`, `documentation`, `fixture(s)`. | done |
| R2.10 | A Git repository inside a folder named in R2.9 (for example a clone under `docs/`) is not found. | gap: enter documentation folders for Git markers only |

## 3. Freshness and restarts

| ID | Rule | State |
| --- | --- | --- |
| R3.1 | A project's saved checks and sizes carry a stamp built from folder metadata and Git files. A result is reused while the stamp matches. | done |
| R3.2 | While the app runs, the watcher reports changes and each project's stamp is computed once until it changes (at most 15 minutes old). | done |
| R3.3 | At startup, a root is rescanned only when its rules version is older, its last pass did not complete, a project is gone, or a walked folder changed. Otherwise only changed projects are checked again. | done |
| R3.4 | A folder deleted outside any project is removed from the catalog without a scan. Other rescans run at most once every 3 minutes. | done |
| R3.5 | A pass that ends partial never removes projects. | done |
| R3.6 | A change inside a project marks it pending and invalidates cleanup evidence at once. Activity, sizes and Git details are measured again only at the scheduled pass (every 15 minutes) or on Check now. Pending marks persist across restart. A pending mark never authorizes or blocks an action by itself. | done |
| R3.7 | A cleanup receipt lowers saved Clean and Deep clean estimates once. Completed and already absent folders leave both scopes, failed and unchosen ones stay, and a repeated receipt changes nothing. A lowered estimate is display only and is measured again at the next pass. | done |

## 4. Build output (Clean)

Clean offers only folders a build tool recreates, recognized by markers next to them, never by name alone.

| ID | Folder | Marker | Handling | State |
| --- | --- | --- | --- | --- |
| R4.1 | `target` | `Cargo.toml` beside it | One unit; hard links lose only this name | done |
| R4.2 | `node_modules` (npm, Yarn) | `package.json` or `pnpm-workspace.yaml` beside it | One unit with the protections in R4.7a | done |
| R4.3 | `node_modules` laid out by pnpm | Same marker; pnpm's `.modules.yaml` and `.pnpm` inside | One unit. Package junctions are removed as links; hard-linked files lose only this name, so pnpm's store is never touched ([pnpm FAQ](https://pnpm.io/faq)). The size shown is apparent; the result shows what was actually freed. | done |
| R4.4 | Python environment | `pyvenv.cfg` or `conda-meta/history` | One unit; only listed, never opened | done |
| R4.5 | `.next` | Next.js project beside it (`package.json` with a `next.config.*` file or `next` dependency) | One unit | done |
| R4.6 | `.next-*` (another `distDir`) | Same project check, plus Next's own `BUILD_ID`, `build-manifest.json`, `trace`, or only a `dev` folder ([distDir](https://nextjs.org/docs/app/api-reference/config/next-config-js/distDir), [isolatedDevBuild](https://nextjs.org/docs/app/api-reference/config/next-config-js/isolatedDevBuild)) | One unit | done |
| R4.7a | Anywhere in a unit | Tracked files, nested Git repositories (including bare), a keep marker, a protected location or an online-only cloud file | Keep the whole folder. Shared storage and linked destinations stay untouched | done |
| R4.7b | Recognized package and build caches | Manifest-backed node_modules or Cargo target, recognized Next.js output, Unity PackageCache or a tool cache (R4.15) | Delete untracked contents as a unit, including SQL, key and settings names. Keep personal names protected in Python environments and other units, except inside installed packages (`site-packages`, `dist-packages`), which ship certificates and fixtures such as certifi's `cacert.pem`. A generic data or cache directory does not qualify by name | done |
| R4.7 | Links inside any unit above | Junctions and symbolic links, such as Turbopack's package links in `.next/node_modules` ([Turbopack config](https://nextjs.org/docs/app/api-reference/config/next-config-js/turbopack)) | Removed as links after revalidation, never followed. Cloud placeholders and other reparse points stop the deletion. | done |
| R4.8 | Unity `Library/PackageCache` | `Packages/manifest.json` | One unit | done |
| R4.9 | Godot `.godot` | Sibling `project.godot`, internal `.gdignore` and `imported/` | One unit, restricted to known top-level cache names | done |
| R4.10 | CMake `build` | Sibling `CMakeLists.txt`, internal `CMakeCache.txt` and `CMakeFiles/` | One unit, restricted to known generator entries. In-source builds and extra top-level files stay out | done |
| R4.11 | Next `dist`, `build`, `*-build` beyond R4.6 | Sibling package and Next config files plus internal `BUILD_ID`, `build-manifest.json` and `server/` | One unit, restricted to known top-level output names. Other custom names stay out | done |
| R4.12 | .NET `bin` and `obj` | A sibling C#, F# or VB project, Debug or Release, a net-prefixed target and a matching assembly. Require matching `.deps.json` for bin or `project.assets.json` for obj | Each is a separate unit. Only recognized assembly, runtime and intermediate entries qualify | done for tested layouts |
| R4.13 | Gradle `build` | Sibling `build.gradle` or `build.gradle.kts`, nonempty class tree under `classes` and JARs under `libs` | One unit for this layout only. Additional directories, including reports or generated source, prevent automatic selection | done for tested layouts |
| R4.14 | Flutter `.dart_tool` | Sibling `pubspec.yaml`, internal `package_config.json` and `flutter_build/<id>/app.dill` | One unit with known package and compiler metadata. Other files and links in these three compiler layouts prevent recognition. APKs stay outside Clean | done for tested layouts |
| R4.15 | Tool caches | A valid `CACHEDIR.TAG` ([Cache Directory Tagging](https://bford.info/cachedir/)), or `.pytest_cache`, `.mypy_cache`, `.ruff_cache` or `.hypothesis` whose own `.gitignore` holds only `*` | One unit, including the tool's database files. A user folder that only ignores itself does not qualify | done |

## 5. Deep clean

| ID | Rule | State |
| --- | --- | --- |
| R5.1 | Deep clean also offers untracked files matched by the repository's own `.gitignore` files. Personal and global excludes are never enough. | done |
| R5.2 | Negated rules (`!pattern`), tracked files, nested repositories, sensitive names (`.env*`, keys, databases) and links are kept. | done |
| R5.3 | Everything inside an ignored folder takes the folder's rule; Git is asked once per folder level, not once per file. | done |
| R5.4 | Reviewed ignored paths use native separators at the Windows Recycle Bin boundary. Ignored-file parent names may contain interior ASCII spaces. Leading or trailing spaces and trailing dots remain excluded. | done |

## 6. Review limits

| ID | Rule | State |
| --- | --- | --- |
| R6.1 | A review lists at most 100,000 entries and reports at most 5,000 items. Beyond that it reports nothing rather than a partial list. | done |
| R6.2 | Files are checked on 8 threads. A review of a 9,000-file synthetic project takes about 1.2 s in a release build. | done |
| R6.3 | Units from section 4 count as one review item, which keeps large dependency folders from reaching R6.1 and from the older per-file limits (32,768 files, 4 GB). | done |
| R6.4 | Deletion always rechecks the reviewed tree first. On Windows, parent directories are pinned during descent and membership is checked before deleting each entry. Nothing from indexing or a cached review authorizes deletion. | done |
| R6.5 | Each live inspection shares the freshly inspected rules and tracked paths across its folders. Windows listings supply regular-file metadata for initial generated-folder review. Direct directory checks and fresh confirmation checks remain mandatory. Each live boundary reads the Git index once and reuses it for its tracked set, policy and tracked-path checks; the closing bracket reads HEAD and the index again. A generated-folder removal runs one final Git, rule and location check between its read-only walk and the first removal. | done |
| R6.6 | Under active watch, Clean can display estimates of any age when checkout identity, configuration and project stamp match. Deep clean requires NTFS continuity for disk reuse. A reported change or gap invalidates session evidence. Each opening gets new IDs. Check again performs live inspection. | done |
| R6.7 | A saved review carries no approval. Rebuild disk-only choices from live evidence before confirmation can act on them. Changed choices require another review. Apply R6.4 even on a cache hit. | done |
| R6.8 | A selected generated directory already absent at confirmation counts as complete with zero bytes. Validate the checkout, ancestor chain and absent leaf. Never substitute a missing parent, link, replacement or ignored file. Remaining selections must independently pass live checks. | done |
| R6.9 | Outside R4.7b, protect database files and their companion logs, shared memory and journals even under an ignored directory. Eligible unrelated scratch files may still be recycled individually. | done |
| R6.10 | A main checkout with linked worktrees can be cleaned. A worktree registered inside the checkout, a registration that cannot be read, or more than 256 registrations block the whole checkout. A stale registration whose folder is elsewhere or missing (Git calls it prunable) does not block. The `.git` folder is never offered. | done |
| R6.11 | At confirmation a reviewed generated folder is revalidated by folder identity and continued eligibility, not by its contents: files a tool wrote inside it after review are deleted with it. A replaced folder, Git or index drift, a keep marker, a staged or tracked file, a protected location or a link stops it. Ordinary files keep the exact check, and every item is checked strictly again within the run. | done |
| R6.12 | A repository with its own `.git` folder inside another repository is cleaned on its own, unless the outer repository tracks files at or below it. Submodules, linked worktrees, bare repositories and folders without Git stay inventory only. | done |
| R6.13 | Leftovers that add no history do not block: an `index.lock` untouched for an hour (a crashed Git), an empty `FETCH_HEAD`, and in a repository without commits, blobs left over from staging a file twice. A commit or tree without a branch (history the review cannot see) still blocks; Archive keeps the stricter rule. A recent lock, a `FETCH_HEAD` naming commits, merges, rebases and the other in-progress states still block. | done |
| R6.14 | When Deep clean finds more ignored files than one review can list (R6.1), it offers what Clean offers and says so, instead of nothing. | done |
| R6.15 | Tracked symbolic links and submodule entries are tracked paths: nothing at or below them is offered, and they do not refuse the whole checkout. A shallow clone and absorbed submodule folders (`.git/modules`) do not block. Conflicted index entries still refuse. | done |
| R6.16 | A generated folder's size from the listing and its own walk may differ while a build or dev server writes into it. The walk is the evidence the deletion uses; the difference alone does not refuse. | done |
| R6.17 | Every item a review lists can be confirmed together, up to the 100,000-entry review limit (R6.1). | done |
| R6.18 | After confirmation each item stands alone. The project is inspected once per run; an item stops only when it changed itself (a reviewed file edited, an ignored folder's contents changed, a generated folder replaced by another folder), Git now tracks it, it lies in a protected location or holds a keep marker. Commits, staging and activity elsewhere in the project stop nothing, and one item's problem never skips the others. A generated folder rewritten by its tool goes as it is now. | done |
| R6.19 | A folder too large to list (over the review limit) is left in place unlisted, and the rest of the project is still reviewed. | done |
| R6.20 | A linked worktree inside the checkout stays in place behind its `.git` file; the rest of the project is cleaned. Without that file the whole project is refused. | done |
| R6.21 | Inside a recognized generated folder, a Git checkout a tool fetched (it names a remote) or created without commits goes with the folder. A checkout with commits and no remote stays protected. | done |
| R6.22 | Out-of-source CMake build trees are recognized by `CMakeCache.txt` and `CMakeFiles` whatever their name or extra contents; `.godot` beside `project.godot` whatever it holds. A `target` or `node_modules` without its manifest is an ordinary folder (Deep clean by its ignore rule), and tool cache names (`.yarn`, `.gradle`, `vendor`) inside a project or package are contents, not the user's caches. | done |
| R6.23 | The review is a saved list per project and mode: the dialog opens on it at once. On accept, the project is checked live once; each accepted item is then deleted, one already gone counts as done, and one no longer offered (now tracked, kept, or no longer generated) is reported on its own while the rest go. Right after the run the project is measured again and its saved lists and sizes replaced. A saved list alone never authorizes deletion. | done |
| R6.24 | Archive allows the Windows download markers (`Zone.Identifier`, `SmartScreen` streams); any other alternate data stream still stops the archive. | done |
| R6.25 | Linked worktrees, submodules and folder projects without Git are cleaned like any checkout. A worktree's or submodule's Git data is found through its `.git` file and checked the same way (no merge, rebase or lock in progress); the outer repository's own submodule entry does not count as tracking files inside it. Without Git nothing is tracked and nothing is ignored, so Deep clean offers what Clean offers; a folder project inside another Git repository is left to that repository. Bare repositories have no working files. | done |
| R6.26 | Archive does what the owner described: choose what to leave out (Deep clean by default, Clean, or an exact copy with Git history), pack the ZIP into archive storage, extract and check it, then delete the project folder (default on). The folder is first moved aside in one step on the same drive and compared with what was packed; if anything differs it is moved back and kept. A brief lock on the folder is retried. | done |
| R6.27 | A Clean or Deep clean archive never fails on what it cannot store. It leaves out `.git`, private files (`.env*`, keys), installed packages, environments, caches and build folders without deleting them, and leaves out and lists links, online-only files, unreadable files, unsafe names and nested repositories. Private files are copied beside the ZIP (`private/`) when the folder is deleted, never into the ZIP. Deep clean also leaves out ignored files such as logs; when the folder is deleted they go to the Recycle Bin first, as one item, and if Windows cannot recycle them everything is put back and the folder is kept. The folder is kept when something left out would be lost (a nested repository with history, an online-only or unreadable file), and the dialog says so before the user confirms. Unpushed commits (also on a detached HEAD) and stashes are pointed out, and deletion is then off by default. Only more than 100,000 files to pack stops the archive, with a next step. | done |
| R6.28 | The cleanup review shows Clean and Deep clean totals side by side as soon as it opens (saved totals until each list is measured), the extra space Deep clean adds, and marks items only Deep clean removes. A Clean review lists what Deep clean would also remove. Lists remembered before a cleanup are dropped after it. | done |
| R6.29 | Project cards show state as a thin colour band on the tile and small marks with hover labels: possible local changes, checked again at the next scan, changed in the last three days, dormant. Card text is the name, kind and last activity date; the license and long signal sentence moved to the details. Archive is in the project right-click menu. | done |
| R6.30 | A project folder another program holds is not an archive error. The move is retried for about ten seconds; then the ZIP is kept, the programs holding files are named when Windows Restart Manager can tell, and "Delete folder" finishes the job once the folder still matches the ZIP. After a project is archived or removed, the list moves to the next project instead of reporting it unavailable. | done |
| R6.31 | Several projects are archived from one dialog: the projects on the left with their status, the selected project's choices on the right, one set of choices can be applied to all, and one button archives them one after another. A project that fails is reported on its own and can be tried again; the others continue. | done |
| R6.32 | Projectarium's own work does not start more background work: an archive's temporary folder never starts a scan of its root, and the "changed" marks a cleanup's own deletions cause are dropped once both scopes are measured again. | done |
| R6.33 | A new archive's ZIP is named `YYYYMMDD-<project>.zip` (local date, then the project's folder name) so it can be moved to long-term storage on its own. Characters Windows does not allow become `-`, reserved device names get `-project`, and a second archive with the same name gets `-2`, `-3`. It still sits in its `archive-<id>` folder with the receipt, manifest and any `private/` files; archives made earlier as `project.zip` keep working. The ZIP also holds its own manifest of what it contains and what was left out. | done |
| R6.33 | Something the user asks for (archive, restore, add, forget, relink) waits up to 30 seconds for a background check that holds the catalog, instead of failing with "Catalog busy". | done |
| R6.34 | At startup, archives made as `project.zip` are renamed once to `YYYYMMDD-<project>.zip`, dated the day each was archived, with `-2`, `-3` for repeats. The receipt is replaced first and the ZIP renamed second; if the app stops in between, the next start finishes the rename. An archive that cannot be renamed keeps working under its old name and is tried again at the next start. | done |
| R6.35 | A recognized disposable folder is deleted in one pass: each member is opened once, for deletion only (no read access, so antivirus does not scan it), checked against the review, then deleted with POSIX semantics that ignore the read-only attribute. Subfolders are pinned and deleted by several threads. On a 40,000-file `node_modules` with read-only files, Confirm went from failing after 17 to 21 s ("Access is denied") to finishing in about 7 s; a plain `remove_dir_all` of the same tree takes 8 to 9 s (`just cleanup-speed`). | done |
| R6.36 | Confirming a cleanup binds the review to a live check and queues it; the dialog closes at once and another review can open. Queued cleanups run one after another in the background, shown in a corner panel (waiting, cleaning n of m, reclaimed, not cleaned) with the receipt one click away, and their projects carry a "cleaning" mark. An update waits for queued cleanups, then stops indexing and background checks itself instead of asking the user to try again. | done |
| R6.37 | A project's change stamp is listed once at a time: a check that finds the same project being listed waits and takes that listing's stamp. Large trees are listed by up to four threads. On a copy of a 300-project catalog, the startup change check is bound by disk listing (about 12 s alone, about 25 s while the window's checks run); a location whose folders changed while the app was closed is rescanned first (15 to 20 s on that catalog). | done |
| R6.38 | Updates follow One-Page: a quiet check a few seconds after startup (silent when updates do not apply or the network is down), a corner notice with the version and its release notes, download progress, then a passive setup that closes and reopens the app. Queued cleanups finish first and indexing stops on its own. Settings shares the same state. `--update-notice` walks it with the update commands answered in the walk's own WebView. | done |
| R6.39 | Work the user waits for (a cleanup or archive review, confirming, a queued cleanup while it runs) goes ahead of background checks: the startup change check and the window's size and activity checks pause between projects while it runs, for at most two minutes each. A root scan is never paused, because it holds the catalog writer. | done |

### What counts as a real risk

A block is right when deleting could lose something Git or a tool cannot give back: tracked or staged files, a keep marker, names that hold secrets or local data outside installed packages (`.env*`, keys, databases), a nested repository, a link or cloud placeholder, a protected or shared location, personal or negated ignore rules, an operation Git may still be running, or a folder replaced since review. A block is a false alarm when it comes from what tools write on their own: files inside generated folders, certificates and fixtures in installed packages, a cache's own `.gitignore` or database, a crashed Git's old lock, or an independent repository that happens to sit inside another. `just library-sweep` reviews every configured project read-only through a throwaway catalog and counts each block by reason, so a new reason can be sorted into one of these two groups.

## 7. Weak spots and research

| Area | Finding | Next step |
| --- | --- | --- |
| pnpm and other link-based installs | pnpm on Windows uses junctions and hard links; deleting its `node_modules` frees only what pnpm did not share. Yarn PnP (`.pnp.cjs`, `.yarn/cache`) and Bun keep packages elsewhere. | Show apparent and freed size separately in the review. Recognize Yarn PnP caches. |
| Next.js 16 | `next dev` writes to `<distDir>/dev`; Turbopack adds package links. | Done (R4.6, R4.7). |
| Linked worktrees | A worktree's `.git` file points into the main repository's `worktrees/<id>`; moved repositories can leave stale pointers ([git-worktree docs](https://git-scm.com/docs/git-worktree)). | Already validated; a stale pointer is skipped. Show "moved worktree" as a hint. |
| Cache tagging | [CACHEDIR.TAG](https://bford.info/cachedir/) marks cache folders (Cargo writes one in `target`). | Treat a valid tag as one more build-output marker, never as the only proof. |
| Other ecosystems | Remaining gaps include additional .NET and Gradle layouts, other CMake layouts, Unreal `Intermediate`/`Saved`/`DerivedDataCache`, other Godot cache layouts, Flutter app builds and additional caches, Swift `.build`, Zig `.zig-cache`, Turborepo `.turbo`, Nx `.nx/cache`, Vite and Parcel caches, Nuxt `.nuxt`/`.output`, SvelteKit `.svelte-kit`, Python tool caches. | Add one at a time, each with its marker and a fixture test. |
| Unusual paths | Names with trailing dots or spaces and 8.3 short names fail the protected-location check and are refused rather than guessed. Very long paths are not measured yet. | Add a long-path fixture. |
