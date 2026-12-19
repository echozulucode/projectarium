---
type: requirements
---
# Indexing rules

These are the rules Projectarium follows to decide what is a project, what is read, what counts as build output, and what a Clean or Deep clean review may offer. Each rule has an ID, its current state, and where it is enforced. [Indexing process](indexing.md) covers when the stages run. [Rules and detections](detections.md) covers observations and duplicates.

States: **done** means implemented and tested. **Gap** means a known weakness with a planned answer. **Decision** means the owner must choose before work starts.

Rules version (`catalog::RULES`) is **4**. Raising it makes the next start rescan every root once.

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
| R2.6 | Folders whose name starts with a dot (`.agents`, `.devenv`, `.vscode`, `.claude`) are never folder projects. A Git repository inside one still is. | done (rules 3) |
| R2.7 | An agent skill (a folder with `SKILL.md`, per the [Agent Skills specification](https://agentskills.io/specification)) is never a folder project. | done (rules 4) |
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
| R4.2 | `node_modules` (npm, Yarn) | `package.json` or `pnpm-workspace.yaml` beside it | One unit; nothing inside is inspected one file at a time | done |
| R4.3 | `node_modules` laid out by pnpm | Same marker; pnpm's `.modules.yaml` and `.pnpm` inside | One unit. Package junctions are removed as links; hard-linked files lose only this name, so pnpm's store is never touched ([pnpm FAQ](https://pnpm.io/faq)). The size shown is apparent; the result shows what was actually freed. | done |
| R4.4 | Python environment | `pyvenv.cfg` or `conda-meta/history` | One unit; only listed, never opened | done |
| R4.5 | `.next` | Next.js project beside it (`package.json` with a `next.config.*` file or `next` dependency) | One unit | done |
| R4.6 | `.next-*` (another `distDir`) | Same project check, plus Next's own `BUILD_ID`, `build-manifest.json`, `trace`, or only a `dev` folder ([distDir](https://nextjs.org/docs/app/api-reference/config/next-config-js/distDir), [isolatedDevBuild](https://nextjs.org/docs/app/api-reference/config/next-config-js/isolatedDevBuild)) | One unit | done |
| R4.7a | Anything else inside a unit | A tracked file, a nested `.git`, a `.projectarium-keep` marker, a protected location or an online-only cloud file | The whole folder stays, with a warning in the review | done |
| R4.7 | Links inside any unit above | Junctions and symbolic links, such as Turbopack's package links in `.next/node_modules` ([Turbopack config](https://nextjs.org/docs/app/api-reference/config/next-config-js/turbopack)) | Removed as links after revalidation, never followed. Cloud placeholders and other reparse points stop the deletion. | done |
| R4.8 | Unity `Library/PackageCache` | `Packages/manifest.json` | One unit | done |

## 5. Deep clean

| ID | Rule | State |
| --- | --- | --- |
| R5.1 | Deep clean also offers untracked files matched by the repository's own `.gitignore` files. Personal and global excludes are never enough. | done |
| R5.2 | Negated rules (`!pattern`), tracked files, nested repositories, sensitive names (`.env*`, keys, databases) and links are kept. | done |
| R5.3 | Everything inside an ignored folder takes the folder's rule; Git is asked once per folder level, not once per file. | done |

## 6. Review limits

| ID | Rule | State |
| --- | --- | --- |
| R6.1 | A review lists at most 100,000 entries and reports at most 5,000 items. Beyond that it reports nothing rather than a partial list. | done |
| R6.2 | Files are checked on 8 threads. A review of a 9,000-file synthetic project takes about 1.2 s in a release build. | done |
| R6.3 | Units from section 4 are never listed file by file, which keeps large dependency folders from reaching R6.1 and from the older per-file limits (32,768 files, 4 GB). | done |
| R6.4 | Deletion always rechecks the reviewed tree first. Nothing from indexing or a cached review authorizes a deletion. | done |

## 7. Weak spots and research

| Area | Finding | Next step |
| --- | --- | --- |
| pnpm and other link-based installs | pnpm on Windows uses junctions and hard links; deleting its `node_modules` frees only what pnpm did not share. Yarn PnP (`.pnp.cjs`, `.yarn/cache`) and Bun keep packages elsewhere. | Show apparent and freed size separately in the review. Recognize Yarn PnP caches. |
| Next.js 16 | `next dev` writes to `<distDir>/dev`; Turbopack adds package links. | Done (R4.6, R4.7). |
| Linked worktrees | A worktree's `.git` file points into the main repository's `worktrees/<id>`; moved repositories can leave stale pointers ([git-worktree docs](https://git-scm.com/docs/git-worktree)). | Already validated; a stale pointer is skipped. Show "moved worktree" as a hint. |
| Cache tagging | [CACHEDIR.TAG](https://bford.info/cachedir/) marks cache folders (Cargo writes one in `target`). | Treat a valid tag as one more build-output marker, never as the only proof. |
| Other ecosystems | Not yet recognized as output: .NET `bin`/`obj`, Gradle `build`, CMake build trees, Unreal `Intermediate`/`Saved`/`DerivedDataCache`, Godot `.godot`, Flutter `.dart_tool`, Swift `.build`, Zig `.zig-cache`, Turborepo `.turbo`, Nx `.nx/cache`, Vite and Parcel caches, Nuxt `.nuxt`/`.output`, SvelteKit `.svelte-kit`, Python tool caches. | Add one at a time, each with its marker and a fixture test. |
| Unusual paths | Names with trailing dots or spaces and 8.3 short names fail the protected-location check and are refused rather than guessed. Very long paths are not measured yet. | Add a long-path fixture. |
