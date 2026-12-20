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
| R4.7b | Recognized package and build caches | Manifest-backed node_modules or Cargo target, recognized Next.js output or Unity PackageCache | Delete untracked contents as a unit, including SQL, key and settings names. Keep personal names protected in Python environments and other units. A generic data or cache directory does not qualify by name | done |
| R4.7 | Links inside any unit above | Junctions and symbolic links, such as Turbopack's package links in `.next/node_modules` ([Turbopack config](https://nextjs.org/docs/app/api-reference/config/next-config-js/turbopack)) | Removed as links after revalidation, never followed. Cloud placeholders and other reparse points stop the deletion. | done |
| R4.8 | Unity `Library/PackageCache` | `Packages/manifest.json` | One unit | done |
| R4.9 | Godot `.godot` | Sibling `project.godot`, internal `.gdignore` and `imported/` | One unit, restricted to known top-level cache names | done |
| R4.10 | CMake `build` | Sibling `CMakeLists.txt`, internal `CMakeCache.txt` and `CMakeFiles/` | One unit, restricted to known generator entries. In-source builds and extra top-level files stay out | done |
| R4.11 | Next `dist`, `build`, `*-build` beyond R4.6 | Sibling package and Next config files plus internal `BUILD_ID`, `build-manifest.json` and `server/` | One unit, restricted to known top-level output names. Other custom names stay out | done |
| R4.12 | .NET `bin` and `obj` | A sibling C#, F# or VB project, Debug or Release, a net-prefixed target and a matching assembly. Require matching `.deps.json` for bin or `project.assets.json` for obj | Each is a separate unit. Only recognized assembly, runtime and intermediate entries qualify | done for tested layouts |
| R4.13 | Gradle `build` | Sibling `build.gradle` or `build.gradle.kts`, nonempty class tree under `classes` and JARs under `libs` | One unit for this layout only. Additional directories, including reports or generated source, prevent automatic selection | done for tested layouts |
| R4.14 | Flutter `.dart_tool` | Sibling `pubspec.yaml`, internal `package_config.json` and `flutter_build/<id>/app.dill` | One unit with known package and compiler metadata. Other files and links in these three compiler layouts prevent recognition. APKs stay outside Clean | done for tested layouts |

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
| R6.5 | Each live inspection shares the freshly inspected rules and tracked paths across its folders. Windows listings supply regular-file metadata for initial generated-folder review. Direct directory checks and fresh confirmation checks remain mandatory. | done |
| R6.6 | Under active watch, Clean can display estimates of any age when checkout identity, configuration and project stamp match. Deep clean requires NTFS continuity for disk reuse. A reported change or gap invalidates session evidence. Each opening gets new IDs. Check again performs live inspection. | done |
| R6.7 | A saved review carries no approval. Rebuild disk-only choices from live evidence before confirmation can act on them. Changed choices require another review. Apply R6.4 even on a cache hit. | done |
| R6.8 | A selected generated directory already absent at confirmation counts as complete with zero bytes. Validate the checkout, ancestor chain and absent leaf. Never substitute a missing parent, link, replacement or ignored file. Remaining selections must independently pass live checks. | done |
| R6.9 | Outside R4.7b, protect database files and their companion logs, shared memory and journals even under an ignored directory. Eligible unrelated scratch files may still be recycled individually. | done |

## 7. Weak spots and research

| Area | Finding | Next step |
| --- | --- | --- |
| pnpm and other link-based installs | pnpm on Windows uses junctions and hard links; deleting its `node_modules` frees only what pnpm did not share. Yarn PnP (`.pnp.cjs`, `.yarn/cache`) and Bun keep packages elsewhere. | Show apparent and freed size separately in the review. Recognize Yarn PnP caches. |
| Next.js 16 | `next dev` writes to `<distDir>/dev`; Turbopack adds package links. | Done (R4.6, R4.7). |
| Linked worktrees | A worktree's `.git` file points into the main repository's `worktrees/<id>`; moved repositories can leave stale pointers ([git-worktree docs](https://git-scm.com/docs/git-worktree)). | Already validated; a stale pointer is skipped. Show "moved worktree" as a hint. |
| Cache tagging | [CACHEDIR.TAG](https://bford.info/cachedir/) marks cache folders (Cargo writes one in `target`). | Treat a valid tag as one more build-output marker, never as the only proof. |
| Other ecosystems | Remaining gaps include additional .NET and Gradle layouts, other CMake layouts, Unreal `Intermediate`/`Saved`/`DerivedDataCache`, other Godot cache layouts, Flutter app builds and additional caches, Swift `.build`, Zig `.zig-cache`, Turborepo `.turbo`, Nx `.nx/cache`, Vite and Parcel caches, Nuxt `.nuxt`/`.output`, SvelteKit `.svelte-kit`, Python tool caches. | Add one at a time, each with its marker and a fixture test. |
| Unusual paths | Names with trailing dots or spaces and 8.3 short names fail the protected-location check and are refused rather than guessed. Very long paths are not measured yet. | Add a long-path fixture. |
