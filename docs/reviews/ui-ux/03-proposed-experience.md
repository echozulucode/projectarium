# 03: Proposed experience

> **Owner decision, 2026-12-19:** keep Clean and Squeaky Clean as two scopes of one cleanup, with Squeaky Clean renamed **Deep clean**. Clean removes typical build, package and cache folders. Squeaky Clean also removes everything matched by the project's `.gitignore`. Recommendations below that fold Squeaky Clean into Clean are superseded by [07](07-work-package-pa-8.1.md) and the revised PA-8.3 there.

## Principles applied

1. **Three verbs.** **Clean** reclaims regenerable output. **Archive** keeps a verified ZIP. **Remove** takes a copy or project off the disk. Everything else is browsing.
2. **The app investigates continuously.** Activity, Git state, reclaimable size and duplicate containment are computed in the background and cached per project. Nothing routine needs a button.
3. **Safety lives in the defaults and the engine, not in ceremony.** What is preselected, what goes to the Recycle Bin and what is never offered carry the safety. Revalidation, identity binding and fail-closed checks stay, invisibly.
4. **Show exceptions only when they apply,** in plain language, next to the item, with a next step.
5. **Technical details are one click away and never in the way.**

---

## 1. Main window

### Layout at 1366×768

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ ◆ Projectarium ▾ │ 🔍 Search 642 projects…                        Ctrl+F │ ☰ ▦ │ ◨ │ ⚙  │ 44px
├───────────────┬──────────────────────────────────────────────────┬───────────────────────┤
│ VIEWS         │ Reclaimable · 38.4 GB in 57 projects  [Clean all…]│ legacy-api            │
│ ▣ All     642 │ ☐ Name           Last worked   Size  Reclaim. ⧉  │ D:\old\legacy-api     │
│ ⬇ Reclaimable │ ☐ legacy-api     3 years      1.4 GB  1.2 GB  2  │ [Clean 1.2 GB][Archive]⋯│
│        38 GB  │ ☐ game-proto     2 years      860 MB  790 MB     │                       │
│ ⏲ Untouched   │ ☐ site-v2   ●    14 months    2.1 GB  1.8 GB  3  │ Last worked 3 yrs ago │
│   6 mo+  211  │ ☐ invoice-gen    11 months    310 MB  280 MB     │ Pushed · no local edits│
│ ⧉ Duplicates  │ ☐ maze-solver    9 months      24 MB      —      │ 1 other copy ›        │
│       23 grp  │ … about 16 rows at 32px                          │ ───────────────────── │
│ ● Unsaved     │                                                  │ README                │
│   work     9  │                                                  │ # Legacy API          │
│ ▤ Archived 14 │                                                  │ …                     │
│ ↺ Activity    │                                                  │                       │
│ LOCATIONS   + │     ┌───────────────────────────────────────────┐│                       │
│ ▸ Projects 412│     │ 3 selected · 3.8 GB  Clean  Archive  ⋯  ✕ ││ Technical details ▸   │
│ ▸ D:\old   230│     └───────────────────────────────────────────┘│                       │
├───────────────┴──────────────────────────────────────────────────┴───────────────────────┤
│ 642 projects · 38.4 GB reclaimable │ ● Checking 120 of 642  ⏸ │               3 selected │ 28px
└──────────────────────────────────────────────────────────────────────────────────────────┘
  sidebar 200px (auto-collapses < 1280px)        list ≈ 846px               inspector 320px
```

### What gets persistent space and what doesn't

| Persistent | Contextual (appears when relevant) | On demand |
|---|---|---|
| Search; smart views with live counts; Locations; result list; per-project summary and primary actions; README; status bar with totals and background progress | Floating selection bar (≥1 selected); filter chips when a filter is active; attention dot (●) only when non-zero; keeper star only inside duplicate groups; root error banner only when a scan fails | Technical details (Git counts, HEAD, date sources, confidence); dialog "What was checked"; root settings; force refresh; license and type facets; Activity row details |

### Removed from the main window

- The three history buttons. One **Activity** view in the sidebar replaces them.
- The **Check output sizes** button. Sizes are measured in the background.
- The **Activity** dropdown with nine ratings. Smart views replace it.
- The persistent location bar with **Forget root**. Use the root context menu instead.
- The duplicate **Add root** button. "+" opens a menu: *Add a folder of projects* and *Add one project*.
- The "Local catalog" badge and the second route to Settings. Settings is the header gear.
- The observation panel in the inspector. Observations become smart views and the "Reclaimable" banner.

### Results

- **List is the default.** Grid is an alternative for people who recognise projects by colour.
- **Columns:** Name · Last worked · Size · Reclaimable · Copies · Status.
  - Status is one icon with a tooltip: unsaved work, no backup, protected, archived.
  - Every column sorts.
- Rows have a fixed height. Unmeasured cells show "—", and filling them in never changes the layout.
- Right-click and **⋯** offer: Open folder · Clean (size) · Archive · Remove… · Compare copies · Protect · Hide from catalog · Copy path.

### Sidebar views

| View | Definition | Default sort |
|---|---|---|
| All | Everything in the catalog | Name |
| Reclaimable | Projects with verified regenerable output | Reclaimable, descending |
| Untouched 6 months+ | Last worked older than the threshold (label reflects the setting) | Oldest first |
| Duplicates | Same-origin groups, with a suggested keeper and removable copies marked | Groups with unique work first |
| Unsaved work | Uncommitted, unpushed, stashed or no remote | Most at risk first |
| Archived | Projects with a verified ZIP; original present or removed | Newest archive |
| Activity | Unified history of cleanups, archives, removals and restores | Newest first |

---

## 2. Inspector, per project

```
legacy-api                                          ⋯
D:\old\legacy-api                          Open folder
[ Clean 1.2 GB ]  [ Archive ]  [ Remove… ]

Last worked 3 years ago · Pushed to origin · No local changes
⧉ 1 other copy: D:\work\legacy-api (preferred)   Compare ›

README
# Legacy API …

Technical details ▸   (HEAD, branches, stashes, dates by source, rating, coverage)
```

- **Status sentences** are built from evidence and appear only when relevant:
  - "3 changed files not committed"
  - "2 commits not pushed"
  - "No remote: this may be the only copy"
  - "Protected from cleanup"
- **Remove the rating words** "Review", "Dormant", "Low" and "High Confidence" from the default view. Age is a date. Risk is a sentence.
- **Multi-selection** shows totals: "5 projects · 6.2 GB · 4.8 GB reclaimable", with the same three actions.

---

## 3. Clean

### Single project

```
┌─ Clean legacy-api ─────────────────────────────────────┐
│ 3 folders · 4.27 GB                                     │
│                                                         │
│ BUILD OUTPUT AND DEPENDENCIES                           │
│ ☑ target          Rust build output          2.14 GB    │
│ ☑ node_modules    npm packages               1.82 GB    │
│ ☑ .venv           Python environment         317 MB     │
│                                                         │
│ OTHER IGNORED FILES — not selected                 ▸ 2  │
│   ☐ build.log      12 KB   ☐ scratch.tmp  4 KB          │
│                                                         │
│ KEPT                                               ▸ 1  │
│   .env and 1 other private file are never cleaned       │
│                                                         │
│ Build output is deleted permanently and can be rebuilt. │
│ Ignored files you select go to the Recycle Bin.         │
│                                     What was checked ▸  │
│                              [ Cancel ]  [ Clean 4.27 GB ]│
└─────────────────────────────────────────────────────────┘
```

Completion is a toast, with the history entry written automatically:

> ✓ Cleaned legacy-api · About 4.27 GB reclaimed · View details

**Sections:**

1. **Build output and dependencies**: manager-verified, **preselected**, deleted permanently.
2. **Other ignored files**: ignored by the project's rules, not tracked, not private-looking. **Unselected**, opted in item by item, sent to the Recycle Bin. This replaces Squeaky Clean.
3. **Kept**: tracked files inside output folders, unknown members, private-looking files (`.env*`, keys, certificates, databases, `*.tfstate`, IDE settings) and protected paths. Each has a one-line reason and **Show in folder**. Never selectable.

**Behaviour:**

- **One confirm, always**, unless something in the selection would be irreversibly lost with no copy anywhere (see [04](04-safety-friction-matrix.md)). Exceptions that are *not selected* never raise the confirmation.
- **No commit, remote or clean working tree is required.** Without Git, manager verification alone qualifies output. With Git, tracked and staged paths stay immune.
- **When the project changes while the dialog is open,** the app rechecks automatically, keeps opt-outs and marks changed rows ("target changed · now 2.3 GB"). There is no expiry text and no **Recheck output** button.
- **A folder with one unknown member** stays unselected with "1 file isn't recognised: `target/notes.md` · Show". Partial cleanup around unknown members is a later investigation (see PA-8.9).

### Many projects

```
┌─ Clean 35 projects ────────────────────────────────────┐
│ 33 projects · 41 folders · 38.2 GB                      │
│                                                         │
│ ☑ legacy-api      target, node_modules         3.96 GB  │
│ ☑ game-proto      target                       790 MB   │
│ … (scroll)                                              │
│                                                         │
│ NOT CLEANED ▸ 2                                          │
│   sketchbook — nothing recognised to clean              │
│   site-v2 — node_modules has 1 unrecognised file  Show  │
│                                                         │
│ Ignored files are not included in batch cleaning.       │
│                              [ Cancel ]  [ Clean 38.2 GB ]│
└─────────────────────────────────────────────────────────┘
```

- **One review and one confirmation for any selection size.** Inspection streams in the background and rows appear as they are verified. The engine chunks internally and revalidates every item at apply.
- **On partial failure,** continue past independent failures. The result reads: "✓ Cleaned 32 projects · 37.9 GB · 1 skipped: target in use by another program · Retry".
- **Projects that are fully processed** (including "nothing to clean") leave the selection.

---

## 4. Archive

```
┌─ Archive legacy-api ───────────────────────────────────┐
│ ZIP of source, history and local changes · ≈ 48 MB      │
│ Save to  D:\Archives\Projects                 Change…   │
│                                                         │
│ ☑ Leave out build output and dependencies (saves 4.2 GB)│
│ ☐ Remove the original after the archive is verified     │
│     The folder goes to the Recycle Bin.                 │
│                                                         │
│ ZIPs aren't encrypted. They include files such as .env. │
│                                     What's included ▸   │
│                                 [ Cancel ]  [ Archive ] │
└─────────────────────────────────────────────────────────┘
```

- **Defaults:**
  - Leave out verified regenerable output.
  - Save to the archive location chosen once in Settings. Catalog storage is the fallback.
  - Keep the original.
- **"Remove the original after the archive is verified"** sends the original to the Recycle Bin, and only after test extraction and a digest match against the live source. If the folder is too large for the Recycle Bin, the dialog says so before archiving and changes the checkbox to "Delete the original permanently (the ZIP will be the only copy)".
- **Batch archive:** one dialog for N projects, using the same defaults. It runs unattended and reports "✓ Archived 18 · 1 failed: locked file · Retry".
- **Completion:** "✓ Archived legacy-api · 48 MB ZIP · Show in folder", plus "· 4.3 GB reclaimed" when the original was removed.

### Restore

From **Archived** or **Activity**, choose **Restore…**:

- It defaults to the original location if that is vacant, otherwise a sibling `legacy-api (restored)`.
- **Change…** opens a folder picker validated by Rust.
- There is no confirmation, because the action is additive.
- The restored folder rejoins the catalog.
- Completion reads: "✓ Restored legacy-api to D:\old\legacy-api · Open folder".

---

## 5. Remove

### Duplicate copies

In **Duplicates**, each group shows:

- a **suggested keeper**: the copy with unique work, else the most recently worked, else the one under the primary root
- a verdict for every other copy:
  - "✓ Everything here is in the kept copy · 380 MB" or
  - "⚠ 2 commits and 3 changed files are only here"

Group actions are **Keep this copy** (star) and **Remove redundant copies (3) · 1.1 GB**.

```
┌─ Remove 3 copies of atlas ─────────────────────────────┐
│ Kept: D:\work\atlas  ★                                  │
│                                                         │
│ ☑ D:\old\atlas-2023     Everything is in the kept copy  │
│ ☑ D:\old\atlas-copy     Everything is in the kept copy  │
│ ☑ D:\work\atlas-bugfix  Everything is in the kept copy  │
│                                                         │
│ Not removable ▸ 1                                        │
│   D:\work\atlas-experiment  1 changed file only here    │
│                            [Archive and remove…]  [Open]│
│                                                         │
│ The copies go to the Recycle Bin.                       │
│                      [ Cancel ]  [ Remove 3 copies · 1.1 GB ]│
└─────────────────────────────────────────────────────────┘
```

- **Proof:** every local commit, branch tip and tag reachable from the kept copy; no stash; working tree and index equal to HEAD, excluding verified regenerable output, which is removed with the copy. Generated output in a candidate does not block removal.
- **The ZIP is optional:** a "☐ Also keep a ZIP of each copy" checkbox.
- **Unique ignored files** (for example `.env`) are listed with "Copy to kept copy" or "Include in a ZIP". They never block silently.

### A project with no other copy

**Remove…** offers two choices:

- **Archive and remove** (recommended): the archive dialog with "Remove the original" checked.
- **Move to Recycle Bin**: one confirm, which names unsaved work if there is any.
  - Folders that don't fit in the Recycle Bin escalate to a typed project name: "This permanently deletes legacy-api, including 2 commits that exist nowhere else. Type *legacy-api* to confirm."

### Hide from catalog

**⋯ → Hide from catalog.** There is no dialog. A toast reads "legacy-api hidden. Files stay on disk · Undo". Hidden projects are listed under Locations → root → Hidden.

---

## 6. Observations become actions

Each smart view has a banner that states the opportunity and offers the action:

| Banner | Action |
|---|---|
| "57 projects hold 38.4 GB of build output" | **Clean all…** (opens the batch dialog) |
| "211 projects untouched for 6+ months · 22 GB" | **Archive…** · **Clean output…** |
| "23 duplicate groups · 41 copies removable · 9.6 GB" | **Review copies** |
| "9 projects have work that isn't saved anywhere else" | **Show** (opens Unsaved work, sorted by risk) |
| "2 archived projects still on disk · 1.4 GB" | **Remove originals…** |

**Ranking:** potential benefit (GB) × confidence. Risk items ("only copy", "unsaved work") are always pinned first, but only when the count is non-zero. The list scales to thousands of projects because each banner is an aggregate, never a per-project notice list.

**Noise control:**
- "Possible changes" from timestamp drift alone is not an attention signal. It needs index or content evidence.
- "No remote" is shown, but it isn't a warning when another copy with a remote exists.

---

## 7. Activity (unified history)

```
Activity                                     Search…   [All ▾]
This month: 46.2 GB reclaimed
───────────────────────────────────────────────────────────────
✓ Cleaned 33 projects · 38.2 GB               Today 14:02   ›
✓ Archived legacy-api · 48 MB ZIP · original removed  Today  Restore ›
✓ Removed 3 copies of atlas · 1.1 GB (Recycle Bin)   Yesterday  ›
⟲ Earlier version: 2 items in quarantine · 6 MB      Restore · Release ›
```

- Every operation is listed, including permanent cleanups.
- Row details hold the receipt data: paths, IDs, hashes, drive readings.
- Legacy quarantine shows as its own rows with **Restore** (to the original location if vacant) and **Release** (Recycle Bin, or permanent with confirmation).

---

## 8. Confirmation and completion microcopy

| Current | Proposed |
|---|---|
| "Review cleanup…" | "Clean…", or "Clean 1.2 GB" once the size is known |
| "Clean build output" / "Squeaky Clean" (dialog titles) | "Clean legacy-api" / "Clean 35 projects" |
| "24 MiB selected · Permanent deletion includes local edits. Cannot be undone." | "Build output is deleted permanently and can be rebuilt." |
| "Squeaky Clean…" / "Build output only…" | Removed. Section header "Other ignored files, not selected" |
| "Review selection" → "Type **e3cea882** to confirm." → "Delete permanently" | One button: "Clean 40.5 MB" |
| "Move to quarantine instead (frees no space)" | Removed. Ignored files go to the Recycle Bin. Build output is always deleted. |
| "Catalog refreshed. Plan expired. Recheck before continuing." / "Recheck output" | Automatic. If relevant: "Updated: target changed since you opened this." |
| "1 deleted · 24 MiB removed · Estimated space reclaimed: 24 MiB · Free space on C: +30.78 MiB · Other activity can affect this reading." | "✓ Cleaned 1 folder · About 24 MB reclaimed · View details" |
| "Receipt and disk space" | "View details" |
| "Cleanup incomplete" | "Cleaned 2 of 3 · target is in use by another program · Retry" |
| "hexconvert · No first commit. Squeaky Clean needs a saved Git baseline to protect your work. Try ordinary artifact cleanup instead." | No message. Ignored files are listed unselected. |
| "sketchbook · Preview requires an independent Git checkout. Folder projects, bare repositories, linked worktrees and submodules are protected." | Verified output is offered as usual. If nothing is recognised: "Nothing to clean in sketchbook." |
| "<item> is tracked by Git. Keep it in place." | "Kept: notes.md is part of your source." |
| "Review checkout removal…" / "Quarantine a checkout" / "Review quarantine" | "Remove…" / "Remove duplicate copy" / (no intermediate step) |
| "Type **QUARANTINE 9931381a6c** to confirm this move." / "Move entire checkout to quarantine" | "Remove 1 copy · 380 MB". Copy goes to the Recycle Bin. |
| "Moving a checkout requires a verified full ZIP with all files…" | Shown only when needed: "This copy has 2 commits that aren't in the kept copy. Archive it first?" **[Archive and remove]** |
| "Shared archive file" | "Some Git files are shared with another copy (hard links). Projectarium can't verify this copy on its own. Show details" |
| "Unencrypted ZIP. The archive may contain credentials, private files and Git history…" (banner) | One line: "ZIPs aren't encrypted. They include files such as .env." |
| "Optional omissions · 0 selected" | "☑ Leave out build output and dependencies (saves 4.2 GB)" |
| "Create and verify ZIP" | "Archive" |
| "Archive receipt" · "21,413 ZIP bytes added · No space reclaimed." | "✓ Archived maze-solver · 21 KB ZIP · Show in folder" |
| "Restore a copy…" / "Restore to a new folder" | "Restore…" / "Restore" |
| "Set keeper… The keeper stays out of bulk selections and cannot be retired…" | "Keep this copy? Projectarium will suggest removing the others when they contain nothing new." |
| "Forget project" (dialog) | "Hide from catalog" (toast with Undo; files stay on disk) |
| "This rating cannot authorize removal." | Removed |
| "Review · High Confidence" | "Last worked today" |
| "Commits outside tracking refs 1" | "1 commit not pushed" (shown only when non-zero) |

---

## 9. Visual system notes

- **One semantic colour per role:**
  - neutral
  - info (accent; never used as data colour)
  - attention (amber, rare)
  - danger (one red)
  - success
- **Sizes:** "1.2 GB" style everywhere, matching Explorer. Raw bytes appear only in details tooltips.
- **Dialogs:** fixed width (560px for single project, 720px for batch), one scroll region, sticky action footer. Nothing expands the dialog sideways.
- **Background work** goes to the status bar ("● Checking 120 of 642 ⏸"). It never inserts banners into the results.
- **Persist** panel state, view mode and column widths. Auto-collapse the sidebar below 1280px.
- **Align with Assetarium and Iconarium:** brand menu, gear menu, three-zone status bar, floating multi-selection toolbar, removable filter chips.
- **Diverge deliberately:** a list instead of a gallery (projects have no thumbnails), and destructive verbs with sizes in their labels.
