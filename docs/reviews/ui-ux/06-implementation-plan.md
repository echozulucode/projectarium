# 06: Prioritized implementation plan

> **Owner decision, 2026-12-19:** keep Clean and Squeaky Clean as two scopes of one cleanup, with Squeaky Clean renamed **Deep clean**. Clean removes typical build, package and cache folders. Squeaky Clean also removes everything matched by the project's `.gitignore`. Recommendations below that fold Squeaky Clean into Clean are superseded by [07](07-work-package-pa-8.1.md) and the revised PA-8.3 there.

> **Owner decision, 2026-12-19:** no typed codes anywhere. Typical cases take one button; any risky items are confirmed together in one batch step. This replaces the typed project name (T3) and typed phrases in every package below, including checkout removal in PA-8.5. See [07](07-work-package-pa-8.1.md).

The packages are ordered by value delivered per unit of risk. Each one can be verified on its own on disposable Windows fixtures, using the existing `verification/walk.mjs` harness extended with the scenarios in [05](05-revised-acceptance-criteria.md).

**Common rule for every package.** The Rust engine's protections stay intact unless the package explicitly says otherwise:
- revalidation at apply
- handle-bound operations
- no-follow for links and junctions
- tracked and staged immunity
- the protect marker
- protected locations

Packages marked **[AUTH]** change a documented product or safety boundary and need the owner's explicit approval before work starts.

| Order | Package | Summary | Complexity | Authorization |
|---|---|---|---|---|
| 1 | **PA-8.1** | Routine cleanup in one confirmation | M | Sign-off on contract gates PA-6.7 and PA-7.3 |
| 2 | PA-8.2 | Reclaimable space in the background, and observations that act | M | None |
| 3 | PA-8.3 | Clean and Squeaky Clean as two scopes of one review; Git as evidence, not a gate (revised in [07](07-work-package-pa-8.1.md#follow-on-squeaky-clean-pa-83-revised)) | L | [AUTH] non-Git cleanup, preselecting ignored files |
| 4 | PA-8.4 | Recycle Bin disposal; retire quarantine for new work | L | [AUTH] new disposal path |
| 5 | PA-8.5 | Remove duplicates by containment proof | L | [AUTH] relaxed proof, optional ZIP |
| 6 | PA-8.6 | Archive with defaults, archive and remove, restore anywhere | M–L | [AUTH] remove original, destination outside catalog |
| 7 | PA-8.7 | List-first layout, smart views, unified Activity | L | None |
| 8 | PA-8.8 | Requirements and vocabulary reconciliation | S–M | [AUTH] amend AGENTS.md and plan §4 |
| 9 | PA-8.9 | Real-world tree coverage (limits, layouts, partial folders) | L | Engineering safeguards |

PA-8.1, PA-8.2 and PA-8.7 can run in parallel because they touch different files:
- PA-8.1: `catalog/src/actions.rs`, `evidence.rs` and the cleanup dialog
- PA-8.2: background sizing and the observation model
- PA-8.7: layout CSS and the shell components

PA-8.8 should start with PA-8.1, so that every package after it lands against reconciled feature files.

---

## PA-8.1 · Routine cleanup in one confirmation

**User problem.** Build-output cleanup is the only action that recovers space today, and it gets harder exactly when the user is being productive:
- A batch that contains any project the app can't clean escalates to a typed code.
- More than 32 projects means a second review and a second confirmation.
- Projects with nothing to clean stay selected afterwards.
- The completion screen reports three numbers and a caveat.

**Proposed change** (no new deletion authority):

1. **Gate on selection, not on the plan.** The direct-confirmation condition (`catalog/src/actions.rs:452-460`) is evaluated over *selected entries only*. Warnings, exclusions and blocked projects that are not selected never require **Review selection** or a typed code. Ordinary verified output always uses one button that names the count and size.
2. **One review per selection.** Inspection streams in chunks of 32, or whatever the engine prefers, behind one progress indicator. The dialog shows two groups:
   - **Ready**
   - **Not cleaned**, collapsed, one line of reason per project

   Apply runs the chunks in sequence, with each item revalidated as today. **Review next N** and the "Cleanup 1–32" selector go away.
3. **Expiry is invisible.** At confirm, a stale plan is rebuilt silently with the same opt-outs. The user is interrupted only if a selected item changed: "target changed since you opened this · now 2.3 GB". Remove **Recheck output**, the "Plan expired" alert and the Expires rows.
4. **Continue past independent failures.** Stop only on systemic failures (catalog storage, volume unavailable). The result lists skipped items with **Retry**.
5. **Completion:**
   - "✓ Cleaned N folders in M projects · About X reclaimed · View details". Drive readings, byte counts, rules and receipt paths go under details.
   - Projects whose every offered entry succeeded, or that had nothing to clean, leave the selection.
6. **Simplify the routine dialog.**
   - Remove "Move to quarantine instead".
   - Keep **Squeaky Clean…** in the Clean dialog as a secondary link that says what it does ("also remove files matched by .gitignore"). Its behaviour is unchanged until PA-8.3. *(Revised: see [07](07-work-package-pa-8.1.md).)*
   - Use human-readable sizes (KB/MB/GB) everywhere.
7. **Record permanent cleanups** in the existing Cleanup history (`ui/RecoveryHistory.tsx`) instead of "No items moved to quarantine". Unifying the histories comes later, in PA-8.7.

**Expected productivity improvement:**

| Task | Before (observed) | After (predicted) |
|---|---|---|
| Clean 35 projects, one of them a folder project | 7 clicks · 8 typed characters · 2 confirmations · 2 inspections · 28 stale selections | 3 clicks · 0 characters · 1 confirmation · 1 streamed inspection · 0 stale selections |
| Clean one project with a protected tracked file in `target` | 4 clicks + Review selection + 8 characters | 4 clicks |
| Clean one project with verified output | 4 clicks | 4 clicks (unchanged) |

**Components affected:**
- `catalog/src/actions.rs`: direct-confirmation predicate, chunked plan, failure continuation, expiry handling
- `catalog/src/evidence.rs`: batch inspection streaming
- `ui/main.tsx`: the `Cleanup` dialog, selection bar, completion and size formatting
- `ui/RecoveryHistory.tsx`
- `ui/SpaceReceipt.tsx`
- `desktop/src/main.rs`: progress events

**Safety implications:**
- Deletion authority is unchanged: the same eligible entries, the same per-item revalidation, the same handle-bound deletion.
- Confirmation still names the action as permanent.
- Risk accepted: one confirmation now covers more than 32 projects. This is mitigated by:
  - the per-item revalidation
  - the explicit size total
  - the fact that only verified regenerable output is eligible

**Estimated complexity:** Medium. About 1–2 weeks including fixtures.

**Dependencies:** none. PA-8.8 should update the affected scenarios at the same time.

**Acceptance criteria:**
- The proposed scenarios *Clean 35 projects with one review and one confirmation*, *A project that cannot be cleaned does not change how I confirm*, *Partial failure continues and reports*, *Finished projects leave the selection*, *A review left open is still usable* and *New work appears before I confirm* pass in the desktop app.
- These existing scenarios still pass, reworded per [05](05-revised-acceptance-criteria.md):
  - routine_build_cleanup *Keep unexpected work visible*
  - recommended_cleanup *Keep a chosen folder*
  - recommended_cleanup *Understand why nothing can be deleted*
  - the drift invariants
- No dialog shows a typed code for build-output cleanup.
- No UI string contains "quarantine", "receipt", "expires" or "KiB/MiB" on the routine path.

**Verification approach:**
- Extend `walk.mjs --recommended` and `--continuity` with:
  - a 35-project disposable catalog, including a folder project, a tracked file inside `target` and a locked file
  - assertions on click count, the absence of a `cleanup-phrase` element and the selection afterwards
- Rust tests:
  - the selected-only gate
  - chunked apply with an injected failure in chunk 2
  - a stale plan rebuilt at confirm with opt-outs preserved
  - a changed item interrupting the confirm
- Source-hash checks on all non-selected fixture content.

---

## PA-8.2 · Reclaimable space in the background, and observations that act

**User problem.** "Where am I wasting disk space?" requires a manual, result-scoped **Check output sizes**. Observations are counts that only narrow the list. Timestamp drift produces false "possible changes" on copied projects.

**Proposed change:**
- Run the bounded size pass in the background after activity checks, at low priority, and cache it per project.
- Show **Reclaimable** on every project.
- Add a sidebar view sorted by reclaimable size.
- Show the total in the status bar.
- Replace the observation list with aggregate banners that carry an action. Each banner opens a pre-scoped Clean, Archive or Duplicates view:
  - "57 projects · 38 GB of build output → Clean all…"
  - "211 untouched 6+ months → Archive… / Clean output…"
- Require index or content evidence before "possible changes" is treated as an attention signal. Metadata-only drift stays in Technical details.

**Expected improvement:**
- Space questions are answered with 0 clicks instead of 1 click plus a wait per result set.
- An observation leads to a cleanup review in 1 click instead of 3–5.

**Components affected:** `ui/OutputSizes.tsx` (becomes a background service), the observation model in `catalog` and `ui/triage.ts`, and the inspector observation panel in `ui/main.tsx`.

**Safety implications:** none. Sizes remain informational and never authorize anything.

**Complexity:** Medium.

**Dependencies:** none. It complements PA-8.1.

**Acceptance:** proposed `observations_drive_action.feature`.

**Verification:**
- Disposable catalog of 200 projects: time to first reclaimable total, UI latency during the pass, cancel on refresh.
- A false-positive fixture with copied timestamps.

---

## PA-8.3 · One Clean dialog: Git as evidence, not a gate [AUTH]

**User problem:**
- Squeaky Clean is a separate mode with its own name, it refuses projects without a first commit, it accepts four file names and it frees no space.
- Folder projects and projects on another drive cannot be cleaned even when their output is verifiable.

**Proposed change:**
- The Clean dialog gains **Other ignored files** (unselected) and **Kept** sections, as in [03 §3](03-proposed-experience.md#3-clean).
- Ignored-file classification uses the repository's own rules plus the index. Remove the first-commit requirement.
- Category rules replace the four-name allowlist, together with a tested private-file denylist that is never offered.
- Manager verification qualifies `target`, `node_modules` and `.venv` in non-Git folder projects.
- Drop these requirements for deletion:
  - the same-volume rule
  - the root ignore rule (becomes informational)
  - a tracked manifest
  - the fsck wording check for unborn repositories
- Ignored files the user selects stay on today's recoverable path until PA-8.4 lands, then move to the Recycle Bin.

**Expected improvement:**
- The uncommitted prototype, the non-Git folder and the other-drive cases go from a dead end to 4 clicks.
- Ignored-file review goes from 7+ clicks and about 28 characters to 1 extra tick per item.

**Components affected:** `catalog/src/evidence.rs`, `policy.rs`, `actions.rs`, `preview/src`, and the `ui/main.tsx` Clean dialog.

**Safety implications:**
- Tracked and staged immunity, unknown-member protection and no-follow stay.
- New risk: ignored-file classification without HEAD. This is mitigated by index-based immunity and unselected defaults.
- Non-Git cleanup relies on manager verification alone.

**Complexity:** Large.

**Dependencies:** PA-8.1. PA-8.4 for full Recycle Bin behaviour.

**Acceptance:** proposed `clean_project.feature`, all rules.

**Verification:**
- Real-Git fixtures:
  - unborn repository with staged files
  - global excludes
  - nested negation
  - a non-Git folder with npm and Python environments
  - a project on a second volume (a VHD fixture)
- Denylist conformance tests.

---

## PA-8.4 · Recycle Bin disposal; retire quarantine for new work [AUTH]

**User problem.** Quarantine frees no space, has no in-app restore or purge for files, requires the same volume, and grows invisibly on the system drive.

**Proposed change:**
- Add a Rust disposal service built on `IFileOperation` with `FOFX_RECYCLEONDELETE`. It must:
  - stage a rename by handle, with identity checks, before recycling
  - check volume support and the quota before starting
  - verify afterwards that the item left the source
  - refuse rather than let Windows delete silently
- Opt-in ignored files use the service.
- Stop creating new quarantines.
- Add **Restore** and **Release** for legacy quarantine in history.
- Keep `origin.key` and the checkout recovery flow for legacy receipts.
- Write v2 receipts with a `disposition` field.

**Expected improvement:**
- Ignored-file cleanup actually frees space once the bin is emptied.
- Users rely on a recovery model they already understand.
- Quarantine storage can finally be reclaimed.

**Components affected:** new `catalog/src/recycle.rs`, `catalog/src/quarantine.rs` (legacy read and restore only), `history`, `ui/RecoveryHistory.tsx`, and the installer continuity fixtures.

**Safety implications:**
- A path-based API is introduced. Staging by handle mitigates the race.
- The quota fallback must escalate explicitly.
- Release of legacy quarantine is irreversible when the item can't be recycled.

**Complexity:** Large.

**Dependencies:** PA-8.3 for opt-in ignored files. Needed by PA-8.5 and PA-8.6.

**Acceptance:** proposed `recycle_bin_limits.feature` and `legacy_quarantine.feature`; the ignored-file scenarios in `clean_project.feature`.

**Verification:**
- Disposable volume fixtures:
  - NTFS with a small bin quota
  - FAT32 VHD
  - a locked file
  - a junction inside the tree
  - a 100k-file tree for timing
  - an upgrade from a 0.2.1 catalog with legacy quarantine present

---

## PA-8.5 · Remove duplicates by containment proof [AUTH]

**User problem.** Removing a redundant clone takes 11 clicks and 21 typed characters, requires a keeper and a ZIP, rejects ordinary clones, and frees nothing.

**Proposed change:**
- Containment proof: every local commit, branch tip and tag reachable from the preferred copy; no stash; index and working tree equal HEAD, excluding verified generated output.
- Drop the identical-HEAD and passive-metadata equality requirements.
- Handle hard-linked objects by verifying content, with a plain explanation when that is impossible.
- Make the ZIP optional.
- Dispose through the PA-8.4 Recycle Bin service.
- Suggest a preferred copy automatically.
- Show a removable verdict per copy in Duplicates.
- Add **Remove redundant copies (N)** as a group action.
- Unique work blocks the copy with a plain explanation and **Archive and remove**.

**Expected improvement:**
- One copy: 11 clicks and 21 characters becomes 3 clicks.
- Four copies: 44+ clicks becomes 3 clicks.
- Space recovered: from negative to the full size of the copies.

**Components affected:** `catalog/src/redundancy.rs`, `removal.rs`, `ui/Removal.tsx`, `ui/DuplicateList.tsx` and `ui/Keeper.tsx`.

**Safety implications:**
- Relaxing the proof is the main risk. It needs new real-Git fixtures:
  - a candidate behind the preferred copy
  - differing `COMMIT_EDITMSG`
  - generated output in the candidate
  - stash
  - unpushed tag
  - detached HEAD
  - hard-linked objects
  - an ignored `.env`

**Complexity:** Large.

**Dependencies:** PA-8.4.

**Acceptance:** proposed `remove_duplicate.feature`. The existing removal *Investigate work missing from the keeper* and *A replacement occupies the old location* scenarios still pass.

**Verification:** a disposable bare remote with five clones, as in the existing observations walk, with the proof fixtures above and source hashes on preferred copies.

---

## PA-8.6 · Archive with defaults, archive and remove, restore anywhere [AUTH]

**User problem.**
- Archiving never frees space.
- It includes build output by default.
- It refuses common Git setups.
- It needs one attended approval per project.
- It restores only into private storage.

**Proposed change:**
- Leave out verified generated output by default.
- Let the user choose the archive location once in Settings, through a Rust-owned picker with root-overlap and protected-location checks.
- Turn Git-fidelity checks into a label instead of blockers.
- Offer "Remove the original after the archive is verified". It uses the Recycle Bin, or permanent deletion with T3 when the folder doesn't fit.
- Batch archive takes one decision and runs unattended.
- Restore defaults to the original location when vacant, and the restored project rejoins the catalog.

**Expected improvement:**
- Archive 20 projects: 42 attended clicks becomes 3.
- Archiving becomes a way to reclaim space.

**Components affected:** `catalog/src/archive.rs`, `source.rs`, `ui/ArchiveQueue.tsx`, `ui/SettingsDialog.tsx` and the archive dialogs in `ui/main.tsx`.

**Safety implications:**
- Removing the original is gated on test extraction plus a digest match against the live source immediately before removal, and on the protect marker.
- It reverses plan §4.3.

**Complexity:** Medium to large.

**Dependencies:** PA-8.4.

**Acceptance:** proposed `archive_project.feature`. The existing archive failure outline and *Retry only the failed archive* still pass.

**Verification:** extend `walk.mjs --archive` with a remove-original run, a source change after packing, an oversized original, restore to the original location and restore beside an occupied location.

---

## PA-8.7 · List-first layout, smart views, unified Activity

**User problem.**
- About 35 persistent controls.
- Decorative tiles hide decision data.
- Three history views.
- Library-wide observations and Git plumbing push the README below the fold.
- Layout shifts during background work.

**Proposed change.** Implement the layout in [03 §1–2 and §7](03-proposed-experience.md):
- a sortable list by default
- smart views
- a floating selection bar
- an inspector with a plain status line and Technical details
- a root context menu instead of the location bar
- one Activity view
- a status bar with totals and progress
- persisted panel state
- fixed row heights
- **Hide from catalog** with Undo

**Expected improvement:**
- At 1366×768, visible projects go from 12 to about 16.
- Persistent controls go from about 35 to about 12.
- Any past operation can be found from one place instead of three.

**Components affected:** `ui/main.tsx` (split into shell components), `ui/style.css`, `ui/library.css`, `ui/RecoveryHistory.tsx`, plus a new catalog command for hiding projects.

**Safety implications:** Hide is catalog-only.

**Complexity:** Large, but low risk.

**Dependencies:** best after PA-8.2, which supplies the size column.

**Acceptance:**
- proposed `catalog_membership.feature`
- the existing project-grid, search, refresh and large-catalog continuity scenarios still pass
- no layout shift during background checks, measured as the CLS of the results region

**Verification:** walk screenshots at 1280×800, 1366×768 and 1920×1080; keyboard-only navigation; a 1,000-project synthetic catalog.

---

## PA-8.8 · Requirements and vocabulary reconciliation [AUTH]

**User problem.**
- The feature files, README and UI use different names for the same actions.
- Stale quarantine scenarios contradict PA-7.5.
- Engineering invariants are restated in every feature.

**Proposed change:**
- Adopt the vocabulary Clean / Archive / Remove / Preferred copy / Protect / Hide / Activity.
- Reorganise `features/` by capability.
- Move the drift and replay invariants into one `@invariant` suite.
- Apply the Keep / Simplify / Replace / Remove decisions in [05](05-revised-acceptance-criteria.md).
- Amend AGENTS.md ("separate actions with separate review") and plan §4 once the owner approves the direction.

**Complexity:** Small to medium.

**Dependencies:** owner approval of this review.

**Verification:** a Gherkin syntax check, and a traceability table from each scenario to a walk step or Rust test.

---

## PA-8.9 · Real-world tree coverage

**User problem.** Likely refusals of real projects:
- `target` folders over 4 GiB
- `node_modules` over 32,768 entries, with dot-files or non-ASCII names
- Python versions other than 3.13
- uv, Poetry and conda environments
- pnpm and Yarn layouts

**Proposed change:**
- Streaming verification without a handle held per member.
- Widen the dot-file and name rules while keeping the secret-name vetoes.
- Add manager layouts, each with positive and negative fixtures.
- Investigate partial-folder cleanup around unknown members.

**Complexity:** Large.

**Safety implications:** "unknown member → protected" stays the rule.

**Verification:** realistic generated fixtures at 100k+ files and 10+ GiB, built offline from synthetic packages.

---

## Before and after: interaction costs

Before figures were observed in the running app, or traced where marked. After figures are predicted.

| Scenario | Before | After | Package |
|---|---|---|---|
| Clean a Rust project | 4 clicks · 1 confirm | 3 clicks (inline "Clean 2.1 GB") · 1 confirm | 8.1, 8.7 |
| Clean an uncommitted prototype, including ignored files | 4 clicks; ignored files: dead end | 4 clicks; ignored files +1 tick each | 8.3 |
| Clean a non-Git project | Dead end | 4 clicks · 1 confirm | 8.3 |
| Review uncertain files | 7+ clicks · ~28 characters · 0 bytes freed | +1 tick per item in the same dialog · Recycle Bin | 8.3, 8.4 |
| Clean 35 projects | 7 clicks · 8 characters · 2 confirms · 2 inspections | 3 clicks · 1 confirm · 1 inspection | 8.1 |
| Find where space is wasted | 1 click + manual size check per result set | 0 clicks (column, view, total) | 8.2 |
| Compare duplicates and pick a keeper | 2 + k + 2 clicks; removability unknown | 1 click; preferred copy suggested, verdict per copy | 8.5 |
| Remove one duplicate | 11 clicks · 21 characters · 4 dialogs · space goes down | 3 clicks · 1 dialog · full size reclaimed | 8.5 |
| Remove 4 redundant copies | 44+ clicks · 84 characters | 3 clicks | 8.5 |
| Archive an old project | 4 clicks · build output included · no space freed | 3 clicks · output left out · optionally reclaims the original | 8.6 |
| Archive 20 projects | 42 attended clicks (traced) | 3 clicks, unattended | 8.6 |
| Restore an archive | 3 clicks + close · restores into private storage | 2 clicks · original location · rejoins the catalog | 8.6 |
| Find a past cleanup | Not shown in any history | 1 click (Activity) | 8.1, 8.7 |
| Hide a discovered project | Impossible (forget the whole root) | 2 clicks · Undo | 8.7 |
