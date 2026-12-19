# PA-8.1 work package: Clean and Deep clean without the ceremony

**Status:** Approved in direction; not started. Both owner decisions are recorded under [Approvals](#owner-decisions). Nothing here is implemented.

**Confirmation rule (owner, 2026-12-19):** "I never wanted a code. I want to make it easy for typical case and confirm the batch of any risky items." So no flow in PA-8.1 asks the user to type anything. Routine output is one button. Selected items that carry a risk are gathered into one list and confirmed together, once, with a button.

**Decision this plan adopts:** Clean and Deep clean (formerly Squeaky Clean) both stay, as two different *scopes* of one cleanup.

| Scope | Purpose | What it removes |
|---|---|---|
| **Clean** | Routine, everyday | Typical build, package and cache folders: `target`, `node_modules`, `.venv`/`venv` today, plus caches as later packages add them. All manager-verified and regenerable. |
| **Deep clean** | Deeper, occasional | Everything **Clean** removes, plus everything the project's own `.gitignore` rules match, so the checkout ends up close to a fresh clone |

The review recommended folding Deep clean into a single dialog. The owner wants the distinction kept, and the distinction is sound: the two scopes answer different questions ("free the usual space" versus "get me back to a clean checkout"), and they carry different risk.

What should go is the *ceremony* around each scope, not the scopes themselves:
- typed codes
- escalation from exceptions the user didn't select
- 32-project groups
- the visible expiry
- the first-commit requirement
- the four-filename limit
- quarantine that frees nothing

PA-8.1 delivers the routine half and leaves Deep clean's *behaviour* unchanged. The sequence that follows [PA-8.3](#follow-on-deep-clean-pa-83-revised) makes Deep clean match its intended meaning.

---

## 1. User problem

Clean is the only action that recovers disk space today, and it gets harder as soon as the user does what the product is for: working through many projects.

Observed on disposable fixtures (see [02 §B5](02-current-experience-audit.md#b5-batch-of-35-o)):
- **Unselected exceptions escalate the batch.** A single folder project in a 35-project selection, with nothing to clean and nothing selected, forced **Review selection** and an 8-character code for the other 31.
- **The 32-project limit shows up as UI.** It appears as a "Cleanup 1–32 / 33–35" selector, then **Review next 3 projects…**, a second inspection and a second confirmation.
- **Selections don't clear.** 28 projects with nothing to clean stayed selected afterwards.
- **The completion screen repeats itself.** It shows three numbers and a caveat. Details show byte integers, ignore rules, a receipt path and an operation ID.
- **Permanent cleanups leave no history.** Cleanup history reported "No items moved to quarantine" after two permanent cleanups.
- **The expiry is visible.** It appears as an "Expires" row, a "Plan expired. Recheck before continuing" alert and a manual **Recheck output** button.

## 2. Outcome

> Select any number of projects, choose **Clean**, read one summary, press one button and see how much space came back.

| Task | Today (observed) | After PA-8.1 (predicted) |
|---|---|---|
| Clean 35 projects, one of them a folder project | 7 clicks, 8 typed characters, 2 confirmations, 2 inspections, 28 stale selections | 3 clicks, 0 typed characters, 1 confirmation, 1 streamed inspection, 0 stale selections |
| Clean one project with a tracked file kept inside `target` | 4 clicks + **Review selection** + 8 characters | 4 clicks |
| Clean one project with only verified output | 4 clicks | 4 clicks (unchanged) |
| Find a past cleanup | Not listed anywhere | Listed in Cleanup history |

## 3. Scope

### In scope

| # | Change | Where |
|---|---|---|
| 1 | **No typed codes; one batch confirmation for risky items.** Only *selected* entries count. When every selected entry is recommended (manager-verified) output, the confirmation is a single button ("Clean 33 projects · 2.4 GB"). Entries with a warning (unrecognised files, a not-recommended folder the user ticked) sit in a **Check these** group, unselected by default. If the user ticks any of them, pressing Clean shows one more step that lists all of them together ("Also delete these 3 items the app couldn't verify?") with **Clean all** and **Skip these**. Nothing is typed. Unselected entries, exclusions and blocked projects never add a step. The engine keeps the distinction: risky entries are applied only when the confirmation names them explicitly. | `catalog/src/actions.rs` (`direct_confirmation` at 452-460; `select_cleanup` 504-537; `confirm_artifacts` 541-557); `ui/main.tsx` `Cleanup` (direct path at 777) |
| 2 | **One review per selection, any size.** The engine inspects the selection in internal chunks of 32 and merges them into one draft. Progress is reported for the whole selection, and entries appear as each chunk finishes. Apply processes every entry, revalidating each one as today. The UI drops the group selector, `part`, **Review next N** and the queue continuation. | `catalog/src/evidence.rs` (`MAX_BATCH` at 10, check at 120); `actions.rs` (`MAX_FILES` at 13, 519; draft assembly); `desktop/src/main.rs` (progress events); `ui/main.tsx` 2143-2153, 2980-2996; `ui/continuity.ts` |
| 3 | **Projects that can't be cleaned are a group, not a banner.** The review shows **Ready** (preselected) and a collapsed **Not cleaned** list with one plain-language reason per project ("Nothing recognised to clean", "1 file in node_modules isn't recognised · Show"). | `ui/main.tsx` cleanup report; the Rust plan gains a per-project `outcome` |
| 4 | **Hide expiry; recheck automatically.** The draft stays valid until a refresh, a change to a selected item, or the end of the session. At confirm, an expired or invalidated draft is rebuilt for the same projects, and the user's opt-outs are carried over by checkout ID and relative path. If every selected entry's evidence is unchanged, apply proceeds with no further prompt. Otherwise the dialog marks the changed rows ("target changed since you opened this · now 2.3 GB") and asks for the one confirmation again. Remove the Expires row, the "Plan expired" alert and **Recheck output** from Clean. | `actions.rs` (`expiration` 124-129, `recheck`, the `expires` field at 303); new `refresh_cleanup`; `ui/main.tsx` 975-989, 1209-1211 |
| 5 | **Continue past independent failures.** An item that fails revalidation, is locked or has changed is recorded and skipped, and the remaining items continue. Only systemic failures stop the run: catalog storage, an unavailable volume or a lost writer lock. The preflight pin pass reports per-item failures instead of rejecting the whole run. | `actions.rs` `execute_cleanup` (preflight 680-698, the `stopped` flag 721-728) |
| 6 | **Completion and selection.** Show "✓ Cleaned 7 folders in 6 projects · About 40.5 MB reclaimed", plus "· 1 skipped · Retry" when something was skipped, and a **View details** disclosure that holds the drive readings, byte totals and per-item results. A project leaves the selection when every offered entry succeeded **or nothing was offered**. Skipped and failed projects stay selected. **Retry** opens a fresh review of just those projects. | `ui/main.tsx` result (680-724); `ui/SpaceReceipt.tsx`; `ui/continuity.ts` (`remainingQueue`) |
| 7 | **Permanent cleanups appear in history.** Cleanup history lists `cleanup-<id>/receipt.jsonl` operations as "Cleaned N folders · X · date", alongside the existing quarantine entries. | `catalog/src/history.rs`; `ui/RecoveryHistory.tsx` (139) |
| 8 | **Routine dialog copy.** Use KB/MB/GB everywhere on this path (one `size()` helper). Remove "Move to quarantine instead" from Clean. Rename the dialog "Clean *project*" / "Clean *N* projects" and the button "Clean *size*". The receipt path, operation ID and Git state move under View details. | `ui/main.tsx` (1045-1046, 1131, 1171, 1213-1235); `ui/SpaceReceipt.tsx` |
| 9 | **Deep clean stays one click away, and loses its typed phrase.** In the Clean dialog, **Deep clean…** moves from beside the primary button to a secondary link that explains the scope: "Deep clean: also remove files matched by .gitignore…". Its typed phrase is replaced by the same batch confirmation as item 1: one button whose label states what will happen ("Move 4 items to quarantine"). Its scope and quarantine disposal stay as they are until PA-8.3 and PA-8.4. | `ui/main.tsx` 1183-1196 |

### Out of scope (later packages)

- Changing what is eligible for Clean: non-Git folders, the first-commit and same-volume rules, tree limits. That is PA-8.3 and PA-8.9.
- Changing Deep clean's behaviour, scope or disposal. That is PA-8.3 and PA-8.4.
- The Recycle Bin, duplicate removal, archive, layout and background sizing. Those are PA-8.2 and PA-8.4 to PA-8.7.

## 4. Safety analysis

| Concern | Today | After PA-8.1 | Why it is still safe |
|---|---|---|---|
| What may be deleted | Verified artifact entries only | **Unchanged** | `choices`, `directory_choice`, policy and the tree verifiers are untouched |
| Revalidation | Per entry at apply, plus a whole-checkout preview comparison | **Unchanged** per entry | The same `preview` / `choices` / `directory_choice` comparison runs before every deletion |
| Handle-bound deletion, no-follow, protect marker, tracked and staged immunity | Yes | **Unchanged** | Not touched |
| Unselected exceptions | Escalate to a typed code | Shown, no escalation | They are excluded from the plan. The code never protected them. |
| Selected risky items | Review selection plus an 8-character code | One extra confirmation that lists every risky item, with a button | The user sees exactly which items are risky and why. Typing a random code added no information. The engine still refuses a risky entry the confirmation doesn't name. |
| Approval scope | ≤32 projects and ≤128 items per confirmation | One confirmation per selection | The summary states the count and total size. Each item is revalidated. Only regenerable output is eligible. |
| Stale approval | Rejected after 300 s; the user rechecks | Rebuilt silently. A changed *selected* item requires a fresh confirmation. | Freshness comes from apply-time revalidation, not from the timer. The rebuilt draft is a new immutable draft. |
| Partial failure | Stops at the first failure | Continues past item failures, stops on systemic ones | Items are independent. Each is revalidated on its own. |
| Deep clean | Typed phrase, quarantine | One labelled confirmation button; quarantine unchanged | Same scope, same disposal. The button names the item count and that items move to quarantine. |

**Residual risk.** Larger selections mean a longer window between the start of inspection and the end of apply, so more items will legitimately change and be skipped. This is reported, not hidden.

**Draft memory.** A merged draft for a few hundred projects is held in memory. Measure it on a 500-project fixture and set a soft ceiling: above it, ask the user to narrow the selection.

## 5. Interface changes (lead-owned contracts)

```rust
// model
pub struct CleanupOptions {
    // existing fields; `expires` stays internal and is no longer rendered
    pub projects: Vec<ProjectOutcome>,            // new: Ready | NotCleaned { reason } per checkout
}
pub struct CleanupResult {                        // returned by confirm
    pub receipt: Option<ActionReceipt>,           // present when apply ran
    pub changed: Vec<ChangedEntry>,               // present when the user must reconfirm
    pub needs_ok: Vec<EntryId>,                   // selected risky entries the confirmation didn't name
    pub options: Option<CleanupOptions>,          // the rebuilt draft when `changed` is non-empty
}

// catalog
fn cleanup_options(ids: Vec<String>, mode, progress)                    // no 32 limit for Artifacts; chunked internally
fn confirm_artifacts(operation_id, selected, risky_ok: Vec<EntryId>, progress)
    // risky selected entries are applied only if listed in risky_ok
    -> Res<CleanupResult>
    // if the draft is stale: rebuild, carry opt-outs, apply when unchanged,
    // otherwise return `changed`
```

The selected-entries gate replaces `direct_confirmation` and the phrase for Artifacts mode. Deep clean keeps `review_cleanup` / `apply_cleanup`, but `apply_cleanup` takes the draft and entry IDs instead of a phrase. The renderer still supplies only draft and entry IDs. Rust never accepts paths.

**File ownership for parallel work**, following the AGENTS.md split:

| Owner | Files |
|---|---|
| Lead | `model/src/lib.rs`, `catalog/src/actions.rs`, `catalog/src/evidence.rs`, `desktop/src/main.rs`, docs |
| History | `catalog/src/history.rs`, `ui/RecoveryHistory.tsx` |
| UI | `ui/main.tsx` (Cleanup dialog and selection bar), `ui/continuity.ts`, `ui/SpaceReceipt.tsx`, `ui/style.css` |

## 6. Tasks

| # | Task | Owner | Depends on |
|---|---|---|---|
| T1 | Kickoff with the project-docs skill: record PA-8.1 in `docs/plan.md` and `docs/status.md`. Amend the contract notes for PA-6.7 ("keep typed review for exceptions"), PA-7.3 ("explicit confirmation … for each group") and the Squeaky phrase: no typed codes; one batch confirmation for selected risky items. | Lead | Owner decision, 2026-12-19 |
| T2 | Selected-entries gate; removal of the typed code for Artifacts mode and the typed phrase for Deep clean; `risky_ok` confirmation | Lead | T1 |
| T3 | Chunked inspection and merged draft, the `ProjectOutcome` list, the soft ceiling | Lead | T1 |
| T4 | Silent rebuild at confirm with carried opt-outs; `CleanupResult.changed` | Lead | T2, T3 |
| T5 | Per-item failure continuation; preflight reports per item | Lead | T2 |
| T6 | Permanent cleanup entries in Cleanup history | History | T1 |
| T7 | UI: one review, Ready / Not cleaned groups, one button, changed-row marking, completion line, selection pruning, Retry, size formatting, the Deep clean link | UI | T2–T5 DTOs frozen |
| T8 | Feature files: apply the [05](05-revised-acceptance-criteria.md) reclassification to the Clean scenarios (bdd-gherkin-feature-author), and add the scenarios in §7 | Lead | T1 |
| T9 | Verification (§8), then status, issue and lesson registers updated with what actually ran | Lead | T2–T8 |

## 7. Acceptance criteria

```gherkin
@pa_8_1
Feature: Clean many projects with one decision
  As a developer with years of accumulated projects
  I want one review and one confirmation for routine cleanup
  So that I reclaim space without repeating the same decision

  Background:
    Given my catalog contains projects with verified build output

  Scenario: Clean 35 projects with one review and one confirmation
    Given I selected 35 projects
    And 33 of them have verified build output
    And 2 of them have nothing that can be cleaned
    When I clean the selection
    Then one summary shows the total to be reclaimed for the 33 projects
    And the 2 other projects are listed as not cleaned with their reasons
    And one confirmation cleans the 33 projects
    And I am never asked to type a code

  Scenario: Risky items I choose are confirmed together, once
    Given I selected 10 projects
    And 3 items in them contain files the app couldn't verify
    When I tick those 3 items and clean the selection
    Then one confirmation lists the 3 items and why each is risky
    And confirming it cleans the routine output and the 3 items together
    And I am never asked to type anything

  Scenario: Skipping the risky items still cleans the rest
    Given I ticked 3 items the app couldn't verify
    When I choose to skip them at the confirmation
    Then the routine output is cleaned
    And the 3 items are left in place

  Scenario: A protected file in one project does not change how I confirm
    Given a project's build folder contains a file under version control
    And the rest of its build output is verified
    When I clean the project
    Then the tracked file is listed as kept
    And I confirm the remaining output with a single button

  Scenario: A review left open is still usable
    Given I opened cleanup and left it open for twenty minutes
    And nothing I selected has changed
    When I confirm cleanup
    Then the selected output is deleted
    And I was not asked to review again

  Scenario: A change before confirming is shown, not hidden
    Given I am reviewing verified build output in two projects
    And new work appears in one project's build folder before I confirm
    When I confirm cleanup
    Then I see which folder changed
    And the folders I unselected stay unselected
    And nothing is deleted until I confirm again

  Scenario: Partial failure continues and reports
    Given I confirmed cleanup of 10 projects
    And a running program locks one project's build output
    When the cleanup finishes
    Then the other 9 projects are cleaned
    And the result names the locked project and why it was skipped
    And I can retry just that project

  Scenario: Finished projects leave the selection
    Given I cleaned a selection of 35 projects
    When the cleanup finishes
    Then only projects that were skipped remain selected

  Scenario: Completion reports reclaimed space and is kept in history
    When I clean a project with 24 MB of verified build output
    Then I see that about 24 MB was reclaimed
    And the cleanup is listed in Cleanup history

  Scenario: Deep clean remains available
    Given I opened cleanup for a project
    When I look for a deeper clean
    Then I can open Deep clean for files matched by .gitignore
    And confirming Deep clean is a single button that says where the files go
```

These existing scenarios must still pass, reworded where [05](05-revised-acceptance-criteria.md) says:
- `recommended_cleanup`: *Accept verified output*, *Keep a chosen folder*, *Understand why nothing can be deleted*
- `routine_build_cleanup`: *Clean local output before a first commit*, *Keep unexpected work visible*, *Leave cleanup without confirming*
- `artifact_folders`: all three manager scenarios and *Protect unique work*
- every drift and replay invariant
- `squeaky.feature`, with its typed-phrase steps replaced by the labelled confirmation

## 8. Verification

**Rust (disposable `TempDir`, real Git):**
- Gate: a plan containing an unselected blocked project, an exclusion and a warning → single confirmation accepted, no phrase.
- Gate negative: a selected risky entry not named in `risky_ok` is not deleted and comes back in `needs_ok`.
- Deep clean applies with draft and entry IDs and no phrase; its scope and quarantine destination are unchanged.
- 40 projects → one draft. Entries from every chunk. Apply crosses the old 32-project and 128-item bounds.
- Stale draft with unchanged items → applied without a new draft prompt. Changed item → `changed` returned, nothing deleted, opt-outs carried.
- A locked file in project 3 of 10 → 9 succeed, 1 skipped with reason. A storage failure → stops.
- History lists permanent cleanup receipts. Legacy quarantine receipts are still listed.
- Existing `catalog` action, drift, marker and tracked-descendant tests pass unchanged.

**Desktop (`verification/walk.mjs`, new `--clean-many` mode, Windows WebView2):**
- A 35-project disposable catalog with Cargo, npm and Python output, one folder project, one tracked file inside `target`, and one file held open during apply.
- Assert:
  - 3 clicks from **Select all** to the result
  - no `[data-testid=cleanup-phrase]`
  - one inspection progress sequence
  - the completion text
  - the skipped project is still selected and the others are cleared
  - Cleanup history shows the operation
  - SHA-256 of every non-selected fixture path is unchanged
- Re-run `just action-check`, `just continuity-check` and `just productivity-check`.
- Record clicks, typed characters, confirmations and elapsed time before and after on the same catalog in `docs/status.md`, as the PA-7 productivity table already does.
- Screenshots at 1366×768 of the review, the changed-row state and the completion.

**Exit gate:**
- `just test` and the walks above pass on Windows.
- Status records what actually ran, the fixture and platform, the remaining risk and the next gate (PA-8.2, or PA-8.3 with its authorization).
- No real project used. No commit unless requested.

**Estimated size:** about 1–2 weeks. Roughly 60% engine and tests, 40% UI.

## Owner decisions

1. **Confirmation rule: decided 2026-12-19.** No typed codes. Routine output is one button; selected risky items are confirmed together in one extra step. PA-8.1 applies this to Clean and Deep clean, replacing the PA-6.7 typed review, the PA-7.3 per-group confirmation and the Squeaky phrase. Deletion authority does not change.
2. **Name: decided 2026-12-19.** The owner chose **Deep clean** in place of "Squeaky Clean". PA-8.1 renames every user-facing label: the dialog link ("Deep clean: also remove files matched by .gitignore…"), the review title and the history labels. Internal identifiers (`PreviewMode::Squeaky`, `squeaky.feature`) keep their names until PA-8.3, so tests stay stable.

---

## Follow-on: Deep clean, PA-8.3 revised

> **Update, 2026-12-19.** After trying PA-8.1 the owner asked for Deep clean to work without a first commit, to cover everything `.gitignore` matches, to delete rather than quarantine, and to show a summary with the list only in the details. That PA-8.3 scope was folded into PA-8.1 ahead of the Recycle Bin, with preselection. See [status](../../status.md#deep-clean-rework-after-owner-feedback-2026-12-19). The table below is kept as the original proposal.

Keeping the two scopes changes the review's PA-8.3. It no longer removes Deep clean. It makes Deep clean do what it was meant to do:

| Today | PA-8.3 revised |
|---|---|
| Four eligible file names (`scratch.tmp`, `generated.tmp`, `build.log`, `compiler.log`) | Everything untracked that the project's own `.gitignore` rules match, at any depth (root and nested rules, with negation honoured) |
| Requires a first commit | Uses the index to protect tracked and staged paths. No commit required. |
| Separate mode with a second inspection | A scope switch inside the same Clean review (**Clean · Deep clean**). The ignored-file inspection runs only when Deep clean is chosen. |
| Manual selection of every item | **Preselected**, except protected categories |
| Typed phrase | One confirmation that states the scope: "Deep clean · 41 items · 2.6 GB · ignored files go to the Recycle Bin" |
| Quarantine (frees nothing) | Verified build output is deleted. Other ignored items go to the Recycle Bin (PA-8.4). Until PA-8.4 lands, they keep today's recoverable path. |

**Always kept, even in Deep clean.** Each is listed under *Kept* with a reason and shown unselected or not selectable:
- Tracked and staged paths, at any depth.
- Matches that come only from personal or global excludes (`.git/info/exclude`, `core.excludesFile`). These are not the project's stated rules.
- Private-looking files: `.env*`, keys and certificates, credential stores, `*.db`/`*.sqlite`, `*.tfstate`, `local.settings.json`, IDE settings. Shown unselected; the user can tick them deliberately.
- Nested repositories and ignored reference checkouts with unique work (today's reference rule).
- Links, junctions, protected locations and anything under a protect marker.

**Decision for the owner when PA-8.3 starts:** should ignored items be preselected in Deep clean, as above, or start unselected? Preselecting matches "everything stated in .gitignore". The Recycle Bin and the private-file exclusions are what make that safe. That is why PA-8.3's preselection should land with or after PA-8.4.

## Implementation notes (2026-12-19)

- **Clean never has risky entries.** In the engine, every entry Clean offers is verified build output. The typed code came only from warnings elsewhere in the plan. So Clean is now always one button, and the "Check these" group was not needed. The batch confirmation for unverified items applies to Deep clean, where every item is an ignored file.
- **Interface.** One new desktop command, `confirm_cleanup(operation_id, selected, risky)`. It replaces the review, phrase and group commands in the desktop. The older phrase-based engine calls remain for compatibility and tests.
- **Changes after opening.** Instead of a `CleanupResult.changed` list, the engine returns an error that starts with `CHANGED`. The dialog then inspects the same projects again, keeps the user's choices and marks changed rows. Nothing is touched.
- **Not cleaned.** The list is built in the UI from blockers and warnings, rather than a new Rust `ProjectOutcome` type.
- **Retry.** Projects that weren't cleaned stay selected, so pressing Clean again retries them. There is no separate Retry button.
- **Coverage change.** The history walk now checks a permanent cleanup record. Opening a legacy quarantine location is still covered by the Rust history test, but no longer by a desktop walk.
