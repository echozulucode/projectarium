# 01: Executive summary

> **Owner decision, 2026-12-19:** keep Clean and Squeaky Clean as two scopes of one cleanup, with Squeaky Clean renamed **Deep clean**. Clean removes typical build, package and cache folders. Squeaky Clean also removes everything matched by the project's `.gitignore`. Recommendations below that fold Squeaky Clean into Clean are superseded by [07](07-work-package-pa-8.1.md) and the revised PA-8.3 there.

## Overall assessment

The product owner's thesis is correct. **Projectarium is designed around its safety mechanisms, not around the user's workflow.** The engine underneath is excellent and should be kept, mostly out of sight:

- handle-bound deletion
- fresh revalidation before every write
- link no-follow
- tracked-file immunity
- honest receipts

What has gone wrong is that every proof mechanism also became a user-facing concept, a dialog step or a gate.

The read side is close to good. Discovery, background activity checks, Older projects and duplicate grouping all work without being asked. The write side is where the problem sits:

- **The only action that recovers disk space today is build-output cleanup.** Squeaky Clean quarantines, which frees nothing. Duplicate removal quarantines the whole checkout and also requires a new ZIP, so in my run free space *went down*. Archive never removes the original. Delete project is disabled.
- **Friction rises with caution, not with risk.** One non-Git folder in a 32-project selection made the whole batch, otherwise verified, require a typed 8-character code (observed, [16](screenshots/16-batch-typed-code.png)). The exception was not even selected.
- **Git is used as a gate where it is only evidence.** The `hexconvert` message comes from Squeaky Clean, which refuses any repository without a first commit. The index already protects every path that a commit would. Ordinary cleanup of the same uncommitted prototype worked in one confirmation (observed). The user is still steered into a dead end by a link on that same dialog.
- **Internal vocabulary is everywhere:**
  - quarantine
  - receipts
  - Squeaky Clean
  - HEAD
  - index stamp
  - operation IDs
  - "Commits outside tracking refs"
  - "This rating cannot authorize removal"
  - five-minute expiry timestamps
  - SHA-256 values
  - KiB and raw byte counts

I recommend consolidating to **three verbs, one recovery model and one history**:

1. **Clean**: delete regenerable output, with ignored files offered as opt-in.
2. **Archive**: make a verified ZIP, optionally then remove the original.
3. **Remove**: retire a duplicate or an unwanted project.
4. The **Windows Recycle Bin** replaces application-managed quarantine for anything that is not regenerable.
5. One **Activity** history replaces three separate history views.

## The ten most important usability problems

| # | Problem | Evidence | Severity |
|---|---|---|---|
| 1 | Removing a duplicate costs 11 clicks plus a 21-character phrase across 4 dialogs. It requires a keeper and a full ZIP, and it reclaims **no space**: the checkout moves to quarantine on the same drive and the ZIP adds bytes. | Observed, [33](screenshots/33-removal-typed-phrase.png), [36](screenshots/36-checkout-history-after.png) | Critical |
| 2 | A typed code is triggered by *any* exception in the plan, even one the user did not select. A batch is escalated by its least eligible member. | Observed, [16](screenshots/16-batch-typed-code.png); `catalog/src/actions.rs:452-460` | Critical |
| 3 | The most valuable number, reclaimable space, is not computed until the user presses **Check output sizes**. It is labelled "No savings assumed" and is scoped to the current result set. | Traced, `ui/OutputSizes.tsx:84-114` | High |
| 4 | Squeaky Clean is a separate mode with its own inspection and a whimsical name. It requires a first commit, accepts only four file names and quarantines, so it frees nothing. | Observed, [11](screenshots/11-squeaky-hexconvert.png), [11b](screenshots/11-squeaky-log-parser.png) | High |
| 5 | Folder projects without Git and common real-world layouts end in "No items qualify for cleanup". Python other than 3.13, pnpm, Yarn, trees over 4 GiB or 32,768 entries, and dot-files inside packages all hit this. The rules treat Git and size bounds as proof requirements. | Observed, [10](screenshots/10-cleanup-sketchbook.png); traced `trees.rs:119-180`, `actions.rs:175-186` | High |
| 6 | The 32-project review cap is a user concept: a "Cleanup 1–32 / 33–35" selector, then **Review next 3 projects…** with a second inspection and confirmation. After cleaning, 28 projects with nothing to clean stay selected. | Observed, [14](screenshots/14-select-all.png), [18](screenshots/18-batch-continue.png) | High |
| 7 | There are three history views (two clock icons and a text button). After two permanent cleanups, Cleanup history said "No items moved to quarantine". The most common action leaves no visible trace. | Observed, [25](screenshots/25-cleanup-history.png) | High |
| 8 | Observations are noisy and lead nowhere: "32 with local work signals" (of 35), "18 with possible uncommitted changes" (all timestamp drift in the fixture), "29 without a remote". Selecting a notice narrows the list. It never offers the obvious next step. | Observed, [01](screenshots/01-main-1366x768.png) | High |
| 9 | The inspector leads with library-wide observations and Git plumbing: stashes, branches without upstream, a HEAD commit, a "Git group" ID, six flags and three disclaimers. A freshly committed project is rated "**Review** · High Confidence". The README is below the fold at 1366×768. | Observed, [01](screenshots/01-main-1366x768.png), [40](screenshots/40-main-1280x800-hexconvert.png) | Medium |
| 10 | Archive never frees space. It lists every `.git` file including 14 hook samples, warns about encryption every time, shows an expiry time and a Git digest, and restores only into the app's private folder. | Observed, [20](screenshots/20-archive-review.png), [24](screenshots/24-restore-complete.png) | Medium |

## Highest-value improvements

1. **One cleanup review, one confirmation, for any number of projects.**
   - Split the review into *Ready* and *Not cleaned (reason)*.
   - Never escalate the confirmation for unselected exceptions.
   - Batch internally and revalidate per item.
   - A 35-project cleanup goes from 7 clicks, 8 typed characters and 2 confirmations to 3 clicks and 1 confirmation.
2. **Reclaimable space measured in the background** and shown as a sortable column, a sidebar view ("Reclaimable · 38 GB") and a total in the status bar. Observations then become actions: "12 old projects hold 38 GB of build output → Clean".
3. **Recycle Bin instead of quarantine.**
   - Verified generated output: delete permanently.
   - Ignored files the user opts in, whole projects and duplicates: Recycle Bin, with quota and volume checks that fail closed.
   - Existing quarantine data stays listed and gains Restore and Release.
4. **Duplicate removal proven by the keeper, not by a ZIP.**
   - If the keeper contains every commit, branch, tag and changed file, **Remove duplicate** sends the copy to the Recycle Bin in 3 clicks.
   - Unique work blocks the removal in plain language and offers **Archive and remove**.
5. **Git as evidence, not as a gate.**
   - Tracked and staged files stay immune.
   - Nothing else about Git (first commit, remote, clean tree, ignore rule, same volume) blocks cleaning manager-verified output.

## Recommended removals and consolidations

| Remove or consolidate | Replace with |
|---|---|
| **Squeaky Clean** as a separate mode with its own inspection, first-commit rule, four-name limit, typed phrase and quarantine | *(Revised)* Kept as the deeper scope of one Clean review. It covers everything the project's `.gitignore` matches, with private-looking files kept, and confirms once. See [07](07-work-package-pa-8.1.md). |
| **Application-managed quarantine** for new operations | Permanent deletion for verified generated output. The Recycle Bin for everything else. Quarantine remains a legacy recovery view. |
| **Typed confirmation codes and phrases** | A single confirm whose button names the action and size. A typed *project name* is reserved for permanent deletion of unique content with no other copy. |
| **Git-dependent cleanup eligibility** (first commit, root ignore rule, tracked manifest, same volume as the catalog) | Manager verification, plus tracked/staged immunity when Git exists |
| User-visible **five-minute expiry**, **32/128 caps**, **Recheck output**, **Review next N** | Silent rebuild of stale plans, internal chunking, automatic re-inspection that keeps opt-outs |
| **Mandatory ZIP before duplicate removal** | Containment proof against the keeper. The ZIP becomes optional. |
| **Three history views** and receipt jargon | One **Activity** view that leads with "Cleaned 3 folders · 4.3 GB" |
| **Check output sizes** button, **Activity** dropdown, persistent location bar, duplicate **Add root** button, "Local catalog" badge | Background sizing, smart views, root context menu |

## Recommended product direction

> **The application does the investigation. The user makes three kinds of decisions: what to clean, what to keep as a ZIP and what to remove.**

- **Default to a dense, sortable project list**, not decorative folder tiles. It needs columns for Last worked, Size, Reclaimable, Copies and Status.
- **Smart views in the sidebar:** Reclaimable, Untouched 6 months+, Duplicates, Unsaved work, Archived and Activity. They replace the observation panel and the Activity dropdown.
- **Keep the inspector strictly per project.** Show a one-line status ("Last worked 2 years ago · Pushed · No local changes"), primary actions labelled with sizes ("Clean 1.2 GB", "Archive", "⋯") and then the README. Put all Git evidence behind **Technical details**.
- **Use one risk-based confirmation model** (see [04](04-safety-friction-matrix.md)):
  - none, with Undo, for catalog changes
  - one confirm for regenerable or recoverable actions
  - one confirm with highlighted exceptions for mixed plans
  - typed project name only for irreversible loss of unique work

## First recommended package: PA-8.1, "Routine cleanup in one confirmation"

**User problem.** Cleaning build output is the one action that already recovers space. It escalates to typed codes, re-reviews and group-by-group confirmation as soon as anything in the selection is imperfect.

**Change** (no new deletion authority; the engine keeps revalidating every item):

1. Exceptions that are not selected never trigger the typed code. Ordinary verified build output always uses one confirm button that states the count and size ("Delete 7 folders · 40.5 MB").
2. One review covers the whole selection. Projects that cannot be cleaned appear in a collapsed "Not cleaned" group with a one-line reason. Internal 32-project chunks are inspected and applied behind one progress bar, with no **Review next** step.
3. Expiry is invisible: a stale plan is rebuilt silently at confirm, keeping opt-outs, and the user is interrupted only if an item changed. **Recheck output** goes away.
4. Completion reads "✓ Cleaned 7 folders · About 40.5 MB reclaimed · View details". Fully processed projects drop out of the selection, including those with nothing to clean.
5. Remove "Move to quarantine instead" and the Squeaky Clean link from the routine dialog. Squeaky Clean stays reachable from the project's ⋯ menu until PA-8.3.
6. Use human-readable sizes (KB/MB/GB, matching Explorer) everywhere.

**Expected improvement** for a 35-project cleanup (observed today, predicted after):

| | Clicks | Typed characters | Confirmations | Inspections |
|---|---|---|---|---|
| Today | 7 | 8 | 2 | 2 |
| After PA-8.1 | 3 | 0 | 1 | 1 |

**Needs sign-off.** This changes documented gates: contract PA-6.7 ("keep typed review for exceptions") and PA-7.3 ("explicit confirmation … for each group"). It does not widen what may be deleted. See [06](06-implementation-plan.md#pa-81--routine-cleanup-in-one-confirmation) for acceptance criteria and verification.

Implementation should not start until this review has been discussed and approved.
