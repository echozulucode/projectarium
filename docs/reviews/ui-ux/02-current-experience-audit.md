# 02: Current experience audit

**Evidence key:**
- **[O]** observed in the running app on synthetic fixtures
- **[T]** traced from code (file:line)
- **[P]** predicted

**Severity:**
- **Critical**: defeats a primary goal
- **High**: frequent friction or confusion on a core task
- **Medium**: noticeable cost
- **Low**: polish

**Frequency:**
- **Every session**
- **Often**: most cleanup or triage sessions
- **Occasional**
- **Rare**

The circled numbers under each screenshot are callouts keyed to regions of that image.

---

## A. Main window

### A1. Library at 1366×768 [O]

![Main window at 1366×768](screenshots/01-main-1366x768.png)

① **Header, 9 controls.** Panel toggle, search, S/M/L, details toggle, *Cleanup history* (clock), *Checkout history* (clock with arrow), *Archive history* (text button). Three history entry points, and two of them use near-identical icons.

② **Selection bar is always visible.** "Select all (35) · Check output sizes · Select projects to review cleanup or archives". The size check is manual.

③ **Tiles.** A large decorative folder with initials takes about 60% of each tile. The decision data sits in an 11px line: "Review · Dec 18, 2026 · Local Changes?". Only 12 projects are visible ([40](screenshots/40-main-1280x800-hexconvert.png) shows 9 at 1280×800). Nothing on the tile shows size, reclaimable output or age in words.

④ **Observations above the project details.**
- "18 with possible uncommitted changes": in the fixture these were all timestamp drift. File dates were set after commit, which is what a copy or a restore does.
- "32 with local work signals" out of 35.
- "29 without a remote".
- "5 with local, missing or unclear origin".

The counts are true but not actionable. Nothing says what to *do*.

⑤ **Inspector for a project.** Before any human-relevant content the user sees:
- "Local origin"
- Stashes, Branches without upstream, Commits outside tracking refs
- "Local Git records only. Remote backups have not been checked."
- an Activity card reading "**Review** · High Confidence" with a timestamp range to the second

Scrolling further down [41](screenshots/41-inspector-scrolled.png):
- six flags (Staged/Unstaged/Untracked/Ignored/Shallow/Detached)
- three disclaimers, ending "This rating cannot authorize removal."
- HEAD commit, First seen, Last checked, a "Git group" ID
- the README, last

⑥ **Sidebar.**
- Two add actions for roots ("+" and "Add root").
- A license select and an Activity select with 9 options that duplicate the Older view.
- A third route to settings ("Older after 6 months").

⑦ **Status bar.** Settings, counts, a decorative "Local catalog" badge, Refresh and **Force refresh**.

| ID | Finding | Sev | Freq | Impact | Evidence |
|---|---|---|---|---|---|
| M-1 | About 35 persistent controls on the main screen. Assetarium's header has 6 and Iconarium's chrome about 5. | High | Every session | Scanning cost; important controls don't stand out | [O] 01; [T] `ui/main.tsx:2462-2700`, `3370-3696` |
| M-2 | Tiles hide decision data. There are no size, reclaimable, copies or age columns, and sorting is not available in All projects. | High | Every session | Users can't answer "where is my space" without opening projects | [O] 01; [T] `main.tsx:3282-3365` |
| M-3 | Ratings read as instructions. "Review" and "Needs review (22)" label any project with recent commits. "Possible local changes" fires on timestamp drift. | High | Every session | False alarms teach users to ignore the app's signals | [O] 01, 02; [T] `activity` rating rules (plan §3) |
| M-4 | Observations sit in the inspector, re-rank while checks run, and only narrow the list | High | Every session | Scope confusion; moving click targets; no next step | [O] 01, 40; [T] `main.tsx:3370-3452` |
| M-5 | Git plumbing is shown by default in the inspector | Medium | Every session | Cognitive load; exposes internal concepts | [O] 01, 41; [T] `main.tsx:322-410`, `3539-3576` |
| M-6 | After **Refresh**, all activity checks restart ("9 of 36 checked") and observation counts go stale while they rerun | Medium | Often | Users wait to re-learn what they already knew | [O] 40 |
| M-7 | Panel visibility and tile size are not persisted, and both side panels open by default. At 1280×800 the grid gets three columns. | Low | Every session | Lost space on laptops | [O] 40; [T] `main.tsx:1750-1751` |
| M-8 | There is no way to hide one discovered project. **Forget** exists only for individually added folders and whole roots. | Medium | Occasional | The catalog accumulates noise | [T] `desktop/src/main.rs` (no command), `FolderMenu.tsx:154-188` |
| M-9 | Sizes mix "560 bytes", "529.81 KiB", "24 MiB" and "25,166,028 bytes". Explorer uses KB/MB/GB. | Low | Often | Harder comparison | [O] 10, 13 |

### A2. Older projects [O]

![Older projects](screenshots/02-older-projects.png)

This view works. One click gives an oldest-first list with "3y 3mo ago" and "Write · Sep 15, 2023". Two problems remain:
- Every row carries an amber **Changes** badge caused by timestamp drift.
- The full absolute path is repeated on every row.

The list is the most useful screen in the app and should become the default presentation.

### A3. Duplicates [O]

![Duplicates](screenshots/03-duplicates.png) ![Two groups with a keeper](screenshots/35-duplicates-two-groups.png)

Grouping, "3 with possible changes" and the Keep/Keeper toggle are clear. Six problems:

- **No recommendation.** The app does not suggest a keeper or say which copies are removable.
- **"Last commit" is identical for every copy** (they share history), which wastes a column.
- **Removal is not available from this view.** The user must open each copy in the inspector.
- **Hidden prerequisite.** With a local-path origin, clones never group ("Duplicates 0") [O]. The plan intends this, but the UI doesn't explain it.
- **Cryptic blocker.** Clones made with a plain local `git clone` share hard-linked objects. Archive and removal of those clones failed with only "**Shared archive file**" [O] ([32](screenshots/32-removal-review.png)).
- **Silent disabled button.** In the removal dialog, **Review quarantine** stays disabled with no explanation until a keeper is designated, even though the dialog already shows a "Checkout to keep" [O].

---

## B. Cleanup

### B1. Single project, verified output [O]

![Rust cleanup](screenshots/10-cleanup-rust-tool.png) ![Completion](screenshots/12-cleanup-complete-rust-tool.png) ![Receipt details](screenshots/13-cleanup-receipt-details.png)

This is the path that works. It takes 4 clicks (select → **Review cleanup…** → **Delete permanently** → Close) and one dialog. Inspection took 2.1 s and deletion 6 s.

Text problems:
- The dialog headline is "24 MiB selected · Permanent deletion includes local edits. Cannot be undone."
- The completion reads "1 deleted · 24 MiB removed / Estimated space reclaimed: 24 MiB / Free space on C: +30.78 MiB · Other activity can affect this reading." That is three numbers for one fact.
- The details section shows "25,166,028 bytes deleted", the matched ignore rule, "Git state", a receipt file path and the operation ID.
- **Squeaky Clean…** sits next to the primary button as a peer.

The uncommitted prototype (`hexconvert`), Python `.venv` and npm `node_modules` cases were identical: 4 clicks [O].

### B2. Uncommitted prototype and Squeaky Clean [O]

![Squeaky Clean on hexconvert](screenshots/11-squeaky-hexconvert.png)

From the same dialog, **Squeaky Clean…** leads to:

> hexconvert · No first commit. Squeaky Clean needs a saved Git baseline to protect your work. Try ordinary artifact cleanup instead.
> No items qualify for cleanup.

This is exactly the real-world message that prompted the review. The user did nothing wrong, the app offered the mode, and the mode then refused. Ignored-file classification needs the index and the ignore rules, both of which exist before the first commit [T] (`catalog/src/evidence.rs:179-185`).

### B3. Ignored files [O]

![Squeaky Clean on log-parser](screenshots/11-squeaky-log-parser.png)

Good behaviour:
- `.env` was not offered.
- `build.log` and `scratch.tmp` were unchecked.

Bad behaviour:
- The header reads "6 MiB to quarantine · **No disk space is freed**."
- It shows the full quarantine folder path under catalog storage.
- Confirming requires **Review selection**, then typing `QUARANTINE SQUEAKY n xxxxxxxx` [T] (`actions.rs:596`).
- Only four file names qualify (`scratch.tmp`, `generated.tmp`, `build.log`, `compiler.log`) [T].

### B4. Non-Git folder project [O]

![Folder project cleanup](screenshots/10-cleanup-sketchbook.png)

**Review cleanup…** is offered, then the dialog says:

> sketchbook · Preview requires an independent Git checkout. Folder projects, bare repositories, linked worktrees and submodules are protected. No items qualify for cleanup.

The project has a valid Python `.venv` that the Python verifier could prove generated without Git.

### B5. Batch of 35 [O]

![Selection](screenshots/14-select-all.png) ![Batch review](screenshots/15-batch-cleanup-review.png) ![Typed code](screenshots/16-batch-typed-code.png) ![Completion](screenshots/17-batch-complete.png) ![Continue](screenshots/18-batch-continue.png) ![Next group](screenshots/19-batch-next-group.png)

| Step | Action | Notes |
|---|---|---|
| 1 | **Select all (35)** | The selection bar gains "Cleanup 1–32 / Cleanup 33–35", **Review cleanup…** and **Archive 35…** |
| 2 | **Review cleanup…** | 21 s inspection of the first 32 projects |
| 3 | Read the review | An amber banner about `sketchbook`, which is **not selected and contributes nothing** |
| 4 | **Review selection** | The title changes to "Confirm permanent deletion" |
| 5 | Type `e3cea882` | 8 characters, required only because of step 3's exception |
| 6 | **Delete permanently** | 7 folders, 40.5 MB, about 2 s |
| 7 | **Review next 3 projects…** | A new inspection (4 s) for projects 33–35 |
| 8 | **Delete permanently** | |
| 9 | Close | **28 projects stay selected**: projects with nothing to clean never leave the selection |

That is 7 clicks, 8 typed characters, 2 confirmations and 2 inspections to clean 8 folders. Remove the one folder project from the selection and the first group drops to a single click [T] (`actions.rs:452-460`).

| ID | Finding | Sev | Freq | Evidence |
|---|---|---|---|---|
| C-1 | An unselected exception escalates the whole plan to a typed code | Critical | Often | [O] 16; [T] `actions.rs:452-460`, `593-597` |
| C-2 | The 32-project cap surfaces as a group selector and a second review | High | Every large batch | [O] 14, 18; [T] `evidence.rs:10` |
| C-3 | Squeaky Clean is offered as a peer action, then refuses before the first commit | High | Often | [O] 11 |
| C-4 | Ignored-file cleanup frees no space (quarantine) and needs a typed phrase | High | Occasional | [O] 11b |
| C-5 | Folder projects are offered cleanup and then refused, even with verifiable output | High | Often | [O] 10-sketchbook |
| C-6 | Reclaimable size requires a manual check; the dialog is the first place size appears | High | Every session | [T] `OutputSizes.tsx:96-104` |
| C-7 | Completion shows three numbers and a caveat. Details expose byte integers, rules, receipt paths and IDs. | Medium | Every cleanup | [O] 12, 13 |
| C-8 | Projects with nothing to clean stay selected after a batch | Medium | Every batch | [O] 18 |
| C-9 | "Recheck output", "Plan expired. Recheck before continuing" and visible expiry put revalidation work on the user | Medium | Occasional | [T] `main.tsx:975-989`, `1209-1211` |
| C-10 | Real-world trees are likely refused outright: over 4 GiB, over 32,768 entries, dot-files such as `.npmignore`, non-ASCII names, Python other than 3.13, pnpm/Yarn | High | Often [P] | [T] `trees.rs:119-180`; `detections.md` |
| C-11 | Permanent deletion is refused for projects on a different volume from the catalog. This is a quarantine requirement applied to deletion. | High | Often on multi-drive machines [P] | [T] `actions.rs:184-186` |

---

## C. Archive and restore

![Archive review](screenshots/20-archive-review.png) ![Archive receipt](screenshots/21-archive-receipt.png) ![Archive history](screenshots/22-archive-history.png) ![Restore confirm](screenshots/23-restore-confirm.png) ![Restore result](screenshots/24-restore-complete.png)

**Archive a small old project:** select → **Archive…** (3.7 s) → **Create and verify ZIP** (5 s) → Close. That is 4 clicks and 1 dialog [O]. Problems with what the user sees:

- **The review** opens with an "Unencrypted ZIP…" warning. It shows the archive path inside catalog storage, a 64-character Git digest and an **Expires** time. It then lists all 30 retained files individually, including `.git/hooks/*.sample` and every object file. Sizes are shown as raw bytes.
- **The result** is titled "Archive receipt" and says "21,413 ZIP bytes added · The source stays in place. **No space reclaimed.**" It also shows Free before/after (−3.73 MB), SHA-256 and Archive ID.
- **Build output is included by default.** Omitting it requires ticking individual paths. A Rust project's `target` would be archived unless the user opts out item by item [T] (README:115).

**Restore:** **Archive history** → **Restore a copy…** → **Restore to a new folder**. That is 3 clicks [O]. The copy lands in `…\state\Archives\archive-<uuid>\restore-<uuid>`, inside private catalog storage. The user can't choose a destination, can't restore to the original location and the result doesn't rejoin the catalog.

| ID | Finding | Sev | Freq | Evidence |
|---|---|---|---|---|
| A-1 | Archive never frees space. There is no "archive and remove" for a single copy. | Critical | Every archive | [O] 21; README:129 |
| A-2 | The review lists every file including Git internals. Warning text and IDs come first. | Medium | Every archive | [O] 20 |
| A-3 | Build output is included by default; per-path opt-out | Medium | Often | [T] README:115 |
| A-4 | Restore goes only into app-private storage | Medium | Occasional | [O] 24 |
| A-5 | Archive refuses common Git setups: custom `core.hooksPath`, installed hooks, historical attribute filters | High | Occasional [P] | [T] `catalog/src/source.rs:72`, `212-303` |
| A-6 | A batch archive needs one attended approval per project | Medium | Every batch | [T] `ArchiveQueue.tsx:44-66` |

---

## D. Duplicate removal

![Keeper](screenshots/30-keeper-confirm.png) ![Removal start](screenshots/31-removal-start.png) ![Typed phrase](screenshots/33-removal-typed-phrase.png) ![History](screenshots/36-checkout-history-after.png)

Observed path, `beacon-old` with keeper `beacon`:

| # | Action |
|---|---|
| 1 | **Duplicates** |
| 2 | **Keep** on `beacon` |
| 3 | **Set keeper** |
| 4 | Select `beacon-old` |
| 5 | **Archive…** |
| 6 | **Create and verify ZIP** |
| 7 | Close |
| 8 | **Review checkout removal…** |
| 9 | **Review quarantine** |
| — | Type `QUARANTINE 9931381a6c` (21 characters) |
| 10 | **Move entire checkout to quarantine** |
| 11 | Close |

Total: 11 clicks, 21 typed characters and 4 dialogs. What the user sees along the way:

- **The confirmation dialog** shows "Nothing is permanently deleted and **no disk space is freed**", then the quarantine path, operation ID, HEAD, "Apparent size 28,842 bytes" and **Expires**.
- **The result:** the checkout sits in `state\checkout-<uuid>\project`, and the ZIP was added. Net free space went **down**.
- **Entry point:** the button only appears after a keeper exists, and **Review quarantine** is disabled without explanation until then.
- **Normal local clones fail** with the unexplained blocker "Shared archive file" because of hard-linked Git objects.

| ID | Finding | Sev | Freq | Evidence |
|---|---|---|---|---|
| D-1 | Removal costs 11 clicks plus 21 characters and frees nothing | Critical | Every removal | [O] 33, 36 |
| D-2 | A mandatory full ZIP duplicates what the keeper already proves | High | Every removal | [T] `removal.rs:193-197` |
| D-3 | The proof requires identical HEAD and branch tips plus byte-identical passive metadata (`COMMIT_EDITMSG`, `description`, hook samples). Ordinary clones fail. | High | Often [P] | [T] `redundancy.rs:240-246`, `335-374` |
| D-4 | Unexplained blockers ("Shared archive file") and a silently disabled button | High | Occasional | [O] 32 |
| D-5 | One copy at a time, so "remove the 4 redundant copies, keep this one" is impossible | Medium | Occasional | [T] `Removal.tsx` |
| D-6 | Recovery depends on a private signing key (`origin.key`) that the user must back up with the catalog | Medium | Rare | README:20 |

---

## E. History, settings and recovery

![Cleanup history](screenshots/25-cleanup-history.png) ![Checkout history](screenshots/26-checkout-history.png) ![Settings](screenshots/27-settings.png)

- **Cleanup history** said "No items moved to quarantine." after two permanent cleanups that deleted 64 MB [O]. Permanent cleanups only appear as `cleanup-<id>/receipt.jsonl` files on disk.
- **Checkout history** and **Archive history** are separate dialogs reached from separate header controls.
- **Settings** is small and clear: inactivity months, concurrency 1–3, read-only archive location. It is reachable from three places.
- File quarantine has no restore and no purge in the app (README:113), so it grows without bound on the system drive.

| ID | Finding | Sev | Freq | Evidence |
|---|---|---|---|---|
| H-1 | Permanent cleanups don't appear in any history | High | Every cleanup | [O] 25 |
| H-2 | Three history surfaces, split by internal mechanism | Medium | Occasional | [O] 01 |
| H-3 | Quarantine has no in-app restore or release | Medium | Rare but costly | README:113 |

---

## F. Measured interaction costs by scenario

Clicks include selecting the project and closing the final dialog. Keys are typed characters.

| Scenario | Clicks | Keys | Dialogs | Decisions | Warnings shown | Technical knowledge needed | Waiting | Source |
|---|---|---|---|---|---|---|---|---|
| First launch: add a root, browse | 3–5 (7–9 to include folder projects via Root settings) | 0 | 1 picker | 1–2 | 0 | "root", "standalone folder projects" | Scan, then background checks | [T] `main.tsx:3713-3743` |
| Find projects older than 6 months | 1 | 0 | 0 | 0 | Amber "Changes" on every row | "Folder dates are estimates" | Grows as checks finish | [O] 02 |
| Clean a Rust project | 4 | 0 | 1 | 1 | 1 line | None | 2 s + 6 s | [O] 10, 12 |
| Clean an uncommitted prototype | 4 (ordinary); dead end if Squeaky is chosen | 0 | 1 | 1 | 0, or 1 blocker | "Git baseline" if Squeaky | 2 s | [O] 10, 11 |
| Clean a non-Git project | 2, then dead end | 0 | 1 | 0 | 1 blocker | "independent Git checkout" | 1 s | [O] 10-sketchbook |
| Clean a Python project | 4 | 0 | 1 | 1 | 1 line | None (fixture used Python 3.13) | 2.4 s | [O] |
| Clean a JavaScript project | 4 | 0 | 1 | 1 | 1 line | None (npm v3 layout) | 1.6 s | [O] |
| Review uncertain (ignored) files | 7 + n ticks | ~28 | 1 (2 inspections) | n + 1 | 2 | quarantine, "baseline", ignore rules | 2 inspections | [O] 11b; [T] `actions.rs:596` |
| Compare duplicates, pick a keeper | 2 + k + 2 | 0 | 1 | 1 | Per-row "Possible changes" | origin, keeper | Activity checks | [O] 03, 30 |
| Clean 35 projects | 7 | 8 | 1 dialog, 4 states | 2 | 1 banner | groups of 32 | 21 s + 4 s | [O] 14–19 |
| Archive an old project | 4 | 0 | 1 | 1 | Encryption banner | omissions, receipts | 3.7 s + 5 s | [O] 20, 21 |
| Remove a duplicate | 11 | 21 | 4 | 4 | 3 | quarantine, keeper, survivor, ZIP | ZIP + Git checks | [O] 33 |
| Restore an archive | 3 + close | 0 | 2 | 1 | 1 | where restores live | 1.8 s | [O] 23, 24 |
| Recover disk space (understand it) | 1 + wait (manual size check) | 0 | 0 | 0 | "No savings assumed" | apparent vs allocated vs free | Size pass | [T] `OutputSizes.tsx` |
| Remove a project from the catalog | 3 (individual folder only); impossible for discovered projects | 0 | 1 | 1 | 0 | root vs project | — | [T] |

**Summary.** The best case is good: 4 clicks to clean one verified project. The worst cases are the ones the product exists for:
- removing duplicates: 11 clicks and 21 characters, and space goes down
- reviewing ignored files: no space freed
- cleaning many projects: an escalated code plus a second group
- archiving to reclaim space: not possible
