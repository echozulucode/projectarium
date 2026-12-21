---
type: design
---
# Indexing process

This page describes how Projectarium builds and maintains its catalog. It covers what runs when, what is saved, when saved results are reused, and which metrics each stage records. The rules for what counts as a project and as build output are in [Indexing rules](indexing-rules.md). Indexing is read-only against projects. It reads folder names, file metadata, bounded root README and license text, and local Git state. It never reads archive contents (ZIP or other) or arbitrary file contents, and it never fetches or runs repository code.

## Stages

| Stage | Runs | Work | Result |
| --- | --- | --- | --- |
| 1. Discover | On add, Refresh, Reindex, app start, watcher | Walk the root. Probe Git markers. Check folder project markers | Project list, published as found |
| 2. Describe | During discovery, per project | Read README title and preview, license evidence, HEAD commit time | Search entries |
| 3. Check | In the background after projects appear | Activity window and Git hints: remote, local work, stashes, origin group | Observation per project |
| 4. Size | In the background, Git checkouts only | Apparent size of recognized build folders | Output size per project |

Stages 1 and 2 happen in the engine during a scan. Stages 3 and 4 are requested by the app for every listed project, two to four at a time. The engine answers from saved results when it can.

### 1. Discover

- The root walk runs on one thread. It enumerates directories, skips dependency and build folder names, and checks folder project markers.
- A folder with a Git marker is handed to one of 8 workers. A worker validates the repository (one or two `git rev-parse` calls), reads its commit time, and walks inside it for nested repositories and submodules with `git check-ignore`. Git process start-up dominates discovery time on Windows, so the workers run in parallel.
- Each worker reports its projects as soon as it finishes a repository. The scan publishes them to the index every 250 ms or every 64 projects, in short transactions. The app re-reads the list while the scan runs, so a first scan of a large root shows projects within seconds.
- Previous membership is removed only when the whole pass completes. A canceled or partial pass never removes a project.

### Freshness

Each root records when its latest pass started. A project is **stale** when:

- its root is unavailable or was never scanned, or
- the latest finished pass of its root started after the project was last confirmed.

A pass that ends partial (for example one unreadable folder or one broken Git pointer) still confirms every project it saw. A pass in progress does not make anything stale: the last confirmed state stays usable until the pass ends. Stale projects are listed but cannot be selected for actions, and background checks skip them.

Before this change, any partial pass marked every project of the root stale. On a large root one unreadable spot was enough to hide every project from the activity views.

### 3 and 4. Saved checks and sizes

Each check and size is saved in the catalog database (table `analysis`) with a **stamp**:

- the checkout's file identity,
- name, size and modified time of each top-level entry (not inside `.git`),
- size and modified time of Git's `HEAD`, `index`, `packed-refs`, `config`, `FETCH_HEAD`, `logs/HEAD`, `refs/heads`, `refs/remotes` and `refs/stash`,
- metadata of the package folder itself and direct metadata checks of Cargo debug and release directories, without listing their contents,
- the combined byte count of recognized .NET, Gradle and Flutter units when present, obtained while checking the compiler layouts,
- a summary of the project's own files: count, total size and newest modification time, with build output, environments, `.git` and nested repositories left out. Folder times count too, so a deletion is seen.

The stamp comes from directory listings only: no file is opened or read. A saved result is reused when all of these hold:

- the stamp is unchanged,
- the file watcher has not reported a change inside the project since it was saved,
- for a check whose activity falls inside the age window, it is younger than a day (the rating moves with the calendar). Sizes and older activity never age out.

A result is saved only if the stamp did not move while measuring. Cleanup forgets the saved results of every project it touched.

### Cleanup inventory

The desktop prepares Deep clean and Clean for an explicitly selected checkout after two idle seconds. Each scope has a separate SQLite analysis row keyed by checkout identity and format version. It holds the inspection report, Git state, choices with byte counts and evidence fingerprints, reasons for exclusions and an optional journal cursor. Operation IDs, action destinations, live file evidence and approval stay out of storage. Changes to configured roots or shared cache paths invalidate reuse. Bump the inventory format in catalog/src/actions/inventory.rs when eligibility rules change. Discovery has its own version.

The watcher marks affected paths immediately, before the discovery debounce. The session keeps up to 64 recent project and scope pairs. A source edit can reuse unchanged generated trees and their sizes across scopes while refreshing Git and the rest of the project. Ordinary ignored files and scratch folders get fresh evidence on a miss. A missed subscription, overflow or periodic reconciliation invalidates session coverage. Directory timestamp hints alone cannot prove freshness.

Clean can reuse an estimate without an age limit after a restart when its project stamp matches. A change inside a generated folder can leave its top-level timestamp unchanged. Treat the bytes as an estimate and compare live evidence before acting. Clean reviews with tracked-folder navigation need live Git evidence on restart.

For Deep clean on Windows, a bounded listing gathers numeric file and directory IDs for optional NTFS replay. It skips reparse targets and abandons capture on placeholders. On reopening under watch, the engine checks the checkout, journal instance and saved position, then compares changed file and parent IDs. It retains no journal paths. Missing access, discontinuities, changes or a limit of 100,000 listing records or 1 MiB of replay cause fresh inspection. The app never creates a journal or requests elevation. Other drives retain same-session reuse where watched.

Saved results are estimates. External Git settings, writes through other hard-link names and delayed filesystem events can make them stale. Check again forces live inspection. Every disk-only selection must match a freshly built choice including Git state, identity and the evidence fingerprint. Confirmation rechecks the tree and each action even when the review was prepared in memory.

### Sizes

Sizes come from directory listings only. On Windows a listing carries each file's size, so no file is opened. The walk lists source folders to find output, and sums Cargo `target` (next to `Cargo.toml`), `node_modules` (next to `package.json` or `pnpm-workspace.yaml`), Python environments (`pyvenv.cfg`, `conda-meta/history`), Unity's `Library/PackageCache`, Next.js, CMake, Godot and the [recognized compiler layouts](indexing-rules.md#4-build-output-clean). Links and junctions are not followed. A project without recognized output shows no size label.

### Startup: only what changed

A Git checkout configured as a root without nested discovery can have no recorded parent directories. A completed scan with a matching ordinary Git directory and no submodule configuration qualifies for direct change comparison. Other empty records still require discovery. The app loads all saved comparison stamps in one query. The app no longer scans every root when it starts. It catches up instead (`catch_up`, CLI `projectarium catch-up`):

1. A root is scanned again only if its last pass did not finish, one of its projects is gone, or one of the folders its last complete pass listed outside repositories has a different modified time. A folder's time moves when an entry in it is added, removed or renamed, so new, moved and deleted projects are found without walking the root.
2. Every other project's stamp is compared with its saved one, 8 at a time. Changed projects get their README, license and Git details read again, and their checks and sizes measured again. Unchanged projects keep everything from the database.

Synthetic tree, 254 projects: startup with nothing changed 0.8 s, no Git calls; with one edited project 0.9 s, then 3.8 s to measure that project again. Before, every start ran a full scan (7 to 11 s) and, after 30 minutes, every check again (about 35 s).

### Nested repositories

Inside a repository, discovery asks Git once for untracked, not ignored folders (`ls-files --others --directory --exclude-standard`) and, when `.gitmodules` exists, once for submodules. Git reports a nested checkout as one untracked folder without entering it. Untracked folders are then probed for a `.git` marker, skipping `node_modules`, `target` and similar. Before, discovery listed up to 1,024 folders per repository and ran `check-ignore` for each level.

### Watcher

The watcher groups events for 400 ms after the last one. Every event first invalidates in-session cleanup evidence for its paths, before any filtering or debounce, so an open review asks to be checked again and confirmation refuses changed evidence. Display work then waits for the scheduled pass (PA-8.10):

| Change | Action |
| --- | --- |
| Inside a known project, ordinary file (sources, `target`, `node_modules`, a burst of writes) | Mark the project pending (`changed`). The app shows it as changed and keeps the earlier results. Nothing is measured until the pass |
| Anything in `.git` or a new nested `.git` | Mark the project pending (`metadata`). Its details are read again at the pass |
| Top-level README, license or `.gitmodules` | Recheck that project and its subtree at once |
| A new folder outside every project | Scan its root at once, at most once per 3 minutes, so new projects appear |
| Other changes outside projects | Scan that root at the pass |
| A listed project folder deleted | Drop it at once without a scan |
| Lost events or overflow | Cheap check at once and drop session coverage |
| A root appearing or disappearing | Rescan the affected roots |

The scheduled pass runs every 15 minutes (`PROJECTARIUM_RECONCILE_MS` in tests). It compares walked-folder times and the stamps of projects not already pending, without Git. A stamp mismatch counts as a lost event for that project. A moved folder, a missing project, an incomplete pass, older rules or a changed root identity rescans that root. Then pending projects are rechecked where needed and reported once through `analysis-changed`, and the app measures each of them again. **Check now** in the location panel runs the same handling immediately. Pending marks live in the catalog, so a restart reconciles them once through catch-up.

On the 51-project synthetic root the idle pass took 90 to 106 ms with no Git process and no walk. Before, every 15 minutes rescanned every root (about 104 Git launches and 2.4 s) and invalidated every saved review. A write burst, a nested edit or a deleted 40,000-file `node_modules` now costs one pending mark and one measurement at the pass (11 Git) instead of immediate and repeated measurement.

After a cleanup the engine lowers the saved Clean and Deep clean estimates once from the receipt (completed and already absent folders leave, failed and unchosen ones stay) and marks the projects pending. The display shows the lowered estimate until the pass measures again.

## Reindex

- **Reindex** in the footer forgets saved checks and sizes for the selected location (or all locations), then scans it again and rereads every README.
- **Reindex** in a project's details forgets that project's saved checks and size, then measures it again.
- **Refresh** scans again and reuses saved results.

## Limits on actions during indexing

While a scan runs, search, browsing and project details stay available, and checks and sizes keep filling in. Clean from a project's details or its right-click menu works during a scan: cleanup has its own lock (`actions.lock`), separate from the index writer, and every review checks the project itself. Multi-project selection, Archive and removal wait until the scan ends. Every action revalidates the project itself; the index is never authorization.

## Progress and problems

The left pane shows one ring: a whole-number percentage that fills clockwise from the top, with the running stage beside it (Finding projects, Checking activity, Measuring build output, Up to date). The percentage weighs the stages 20 / 40 / 40:

- Finding projects: projects found against the previous pass of the same location (held below 95% until the pass ends); a first pass counts as half done until it finishes.
- Checking activity: current projects with a check or a recorded failure, of all current projects.
- Measuring build output: Git checkouts measured or failed, of all Git checkouts.

A stage with nothing to do counts as done. The ring never moves back during a pass (totals grow as projects are found); it starts over only after it showed 100%. While the app looks for changes at startup the stage reads "Looking for changes". The ring turns amber when there are problems, and a **N problems** list below it names each one: a location whose last pass was partial or that is unavailable (with its message), and a project whose activity check failed or whose size could not be measured (with the engine's reason). A pass that did not finish ("stale") is not a problem; the next start finishes it. **Indexing details** sits under the ring.

## Metrics

Every pass records these counters in its scan event (`ScanEvent.counters`), shown under **Indexing details** in the left pane and returned by `projectarium scan`:

| Counter | Meaning |
| --- | --- |
| `projects`, `repositories`, `folders` | Projects found, by kind |
| `dirs` | Folders visited |
| `git` | Git processes started by discovery |
| `git_ms` | Time waiting for Git, summed over workers |
| `jobs`, `workers` | Repositories handed to workers, and how many workers ran |
| `readmes`, `bytes` | README and license documents read, and bytes read |
| `first_ms` | Time until the first project was found |
| `publish_ms` | Time spent writing the index |
| `total_ms` | Whole pass |

Background checks and sizes keep per-session counters by kind (`index_metrics` command, `projectarium index`): reused, measured with average and slowest time, unavailable, and why a saved result was not reused (changed, reported by the watcher, older than the limit, reindexed). Saved results are counted by kind.

### Benchmark

`just index-bench` generates a disposable synthetic tree (default 200 repositories with dependencies and build output, 34 folder projects, nested repositories) in a temporary folder, then times a scan and a background pass. `PA_BENCH_DIR` reuses a tree kept with `--keep`. It never touches real projects.

Results on the development machine (Windows 11, debug build, 254 projects: 220 Git, 34 folders):

| Measure | Before | After |
| --- | ---: | ---: |
| Scan, first project visible | after the whole scan | 0.1 s |
| Scan, complete | 40.0 s | 10.7 s |
| Git processes in discovery | 920 | 920 |
| Checks and sizes, first pass | not measured (one at a time in the app) | 55 s |
| Checks and sizes, repeat pass | same as first | 2.4 s (all reused) |

The first background pass is dominated by Git hint commands (about 13 per repository). Next candidates to optimize, in order: batch the hint commands per repository, skip unchanged repositories in discovery using the saved stamp, and measure sizes with one walk shared with cleanup review.
