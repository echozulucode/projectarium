# 05: Revised acceptance criteria

This is a proposal only. None of the existing files under `features/` have been modified. The scenarios below are tagged `@proposed`. If the owner approves them, they would replace or supersede the scenarios listed as Replace or Remove.

## Assessment of the current requirement set

- **The files are organised by work package, not by user capability.**
  - `keeper_review.feature` mixes keepers, folder discovery, archive drafts and storage receipts.
  - `relink_cleanup.feature` mixes relinking with cleanup.
  - Seven files have no narrative.
  - The point of view switches between "the developer" and "I".
- **One invariant is restated about 14 times across 9 files:** "revalidate before acting and reject a stale approval". These are valuable engineering regression tests, but as product acceptance criteria they crowd out user outcomes.
- **Implementation details leak into the scenarios:**
  - staging area
  - local tracking records
  - "matching both version 2 maps"
  - "compatible stable ABI"
  - quarantine
  - "receipt records one deletion"
  - vacant original location
  - recovery key
  - five minutes
  - confirmation phrase
  - first 32
- **Missing outcomes.** No scenario says "I reclaim X and know it". Observations never lead to an action. There are no scenarios for:
  - cleaning a project without Git
  - removing a duplicate without a new ZIP
  - batch archive with one decision
  - Recycle Bin recovery
- **The files were never reconciled after PA-7.5.**
  - `quarantine.feature` still specifies quarantining verified output.
  - `routine_build_cleanup.feature` specifies deleting it "without a quarantine copy".
  - The README still offers "Move to quarantine instead".
- **Vocabulary drift.** One cleanup action has at least nine names:
  - ordinary
  - routine
  - recommended
  - build
  - artifact
  - Build artifacts
  - permanent
  - "Review cleanup…"
  - "Delete permanently"
- **Duplicate removal has at least four names:**
  - Remove Redundant Checkout
  - Retire a redundant checkout
  - Review checkout removal
  - Move entire checkout to quarantine
- **"Keep" means three things:**
  - the keeper star
  - the `.projectarium-keep` marker
  - "keep a chosen folder" (opt-out)

  Proposed: **Preferred copy** for the star, **Protect** for the marker.

**Strong scenarios to keep as models:**
- Accept verified output (one confirmation)
- Understand why nothing can be deleted
- Investigate work missing from the keeper
- Find the one edited copy
- Go straight to the copy that needs attention
- The selection-continuity scenarios
- The archive failure outline

## Classification of existing scenarios

**Legend:**
- **K**: Keep
- **S**: Simplify
- **R**: Replace
- **X**: Remove from product acceptance. Keep as an `@invariant` engineering or fixture test where noted.
- **I**: Investigate
- **Drift**: merge into the single "Changes during review" rule below

| Feature | Scenario | Class | Reason |
|---|---|---|---|
| routine_build_cleanup | Clean local output before a first commit | K | Core outcome. Reword: "without asking me to commit". |
| routine_build_cleanup | Keep unexpected work visible | K | Merge with artifact_folders "Protect unique work" |
| routine_build_cleanup | Deliberate cleanup | S | Merge with "Reclaim space". The outcome is space reclaimed. |
| routine_build_cleanup | Save work before its first commit | K | Move to the archive feature |
| routine_build_cleanup | Protect a staged output | X | Index race; fixture test |
| routine_build_cleanup | Recover both versions of a draft | X | Plumbing; archive fidelity test |
| routine_build_cleanup | Reclaim space without retaining another copy | K | Drop "quarantine copy" from the wording |
| routine_build_cleanup | Leave cleanup without confirming | K | |
| routine_build_cleanup | New work invalidates deletion | S | Drift. The app rechecks and cleans the rest. |
| recommended_cleanup | Accept verified output | K | Model scenario |
| recommended_cleanup | Keep a chosen folder | K | |
| recommended_cleanup | An exception needs attention | **R** | Says "a separate confirmation is required". Unselected exceptions should not add a gate. |
| recommended_cleanup | Refuse stale approval | S | Drift |
| recommended_cleanup | Preserve ignored work | R | Becomes "ignored files offered, never preselected" |
| recommended_cleanup | Verify a supported layout (outline) | S | Detector internals; move to fixtures |
| recommended_cleanup | Reject a changed project lock | X | Drift; fixture |
| recommended_cleanup | Understand why nothing can be deleted | K | |
| recommended_cleanup | Recheck a changed build without losing a choice | S | Automatic recheck that keeps opt-outs |
| squeaky | Personal rules | K | "Private files are never offered" |
| squeaky | Tracked content | K | Invariant |
| squeaky | Reference checkout | I | Rare. Keep it blocked, but is it worth a user concept? |
| squeaky | One choice for an ignored scratch folder | S | Folder-level choice is good; the four-name allowlist is too narrow |
| squeaky | Keep a mixed ignored folder intact | R | Let the user expand the folder and choose items |
| quarantine | Deliberate selection | X | Duplicate of "Accept verified output" |
| quarantine | Confirming reviewed files | **R** | Quarantine retired; opted-in items go to the Recycle Bin |
| quarantine | Changed checkout | S | Drift |
| quarantine | Reusing a confirmation | K | `@invariant`: idempotency |
| quarantine | Quarantine the remaining Cargo output | X | Fixture |
| quarantine | Preserve output shared outside a build | K | Hard-link safety, reworded |
| quarantine | Honor a late keep marker | S | Drift; Protect stays a user concept |
| quarantine | Locate a folder moved during an earlier cleanup | R | Becomes legacy quarantine recovery |
| quarantine | A different folder occupies the recorded location | K | Legacy recovery |
| archive | Local work survives a round trip | K | Reword the Git terms |
| archive | Explicit artifact exception | **R** | Default should leave out verified output |
| archive | Failed preservation (outline) | K | |
| archive | Interrupted archive beside a completed one | S | "Incomplete archive listed and discardable" |
| archive | Retry only the failed archive | K | |
| archive | Find a verified copy after restarting | K | |
| archive | Leave a retry without approving it | S | Remove the "press Escape" step |
| removal | Review the exact checkout | **R** | Requires a complete archive and quarantine. Prove containment instead. |
| removal | A matching origin is insufficient (outline) | S | Keep the uncommitted, stash and missing-history examples. An ignored file should be offered, not silently block. |
| removal | A confirmation cannot be reused (wrong phrase) | X | Typed phrase retired |
| removal | A confirmation expires (five minutes) | **R** | Recheck at confirm; no timer |
| removal | A review becomes stale | S | Drift |
| removal | The backup becomes unusable | S | Only when removal depends on an archive |
| removal | Recover a retired checkout | R | Recycle Bin, legacy quarantine or archive restore |
| removal | A replacement occupies the old location | K | |
| removal | Investigate work missing from the keeper | K | Model scenario |
| keeper_review | Retain a keeper across restarts | K | Rename to "preferred copy" |
| keeper_review | A keeper changes after review | K | Invariant |
| keeper_review | An old checkout lacks commit history | K | Move to activity |
| keeper_review | Check storage after archiving | S | Completion feedback |
| keeper_review | Check storage after cleanup | X | Quarantine-specific |
| keeper_review | Select duplicate projects around a keeper | K | |
| keeper_review | Look for standalone programming projects | K | Move to discovery |
| keeper_review | Archive a draft before its first Git commit | S | Merge with routine "Save work…" |
| keeper_review | Know what moving output will do to the drive | X | Specifies that quarantine frees no space |
| keeper_review | Check the cost of keeping a ZIP | K | |
| artifact_folders | Clean an interrupted Rust build / JavaScript packages / Python environment | K | Drop "receipt records one deletion" |
| artifact_folders | Protect unique work in a generated folder | K | |
| artifact_folders | Stop on drift | S | Drift |
| artifact_folders | Review additional tool outputs (outline) | S | Detector internals |
| artifact_folders | Unknown additions stay protected (outline) | I | Whole folder ineligible. Consider partial cleanup. |
| relink_cleanup | Confirm, decline, refuse a relink | K | |
| relink_cleanup | Review a generated dependency folder | X | Duplicate |
| relink_cleanup | Preserve a changed tree | S | Drift |
| relink_cleanup | Understand missing Git history | R | "No commit needed" |
| relink_cleanup | Check a cleanup result | S | Completion feedback |
| large-catalog | Find quiet projects; Prioritize unfinished work; Select matching; Review selected for cleanup; Keep working while results change; A replacement never inherits a selection | K | |
| large-catalog | Decide separately for each archive | **R** | One decision for the batch; per-project review optional |
| large-catalog | Continue after the first group | **R** | Encodes the 32 cap; one review for 35 |
| large-catalog | Keep incomplete projects available | S | Merge into partial failure |
| large-catalog | Find the largest build folders | S | Sizes measured in the background |
| large-catalog | Cancel a size check | I | Moot if sizing runs in the background |
| large-catalog | A project leaves the unchecked list; Make room for the selected project | S | Internal wording or layout detail |
| observations | Find the one edited copy; Find a project without a remote; Distinguish missing evidence; An unavailable copy is not counted as clean; Go straight to the copy | K | |
| observations | Notice work beyond the current files | S | Jargon ("local tracking records") |
| deliberate-review | Inspect an observation; Preserve an edited copy; Preserve a protected copy | K | |
| deliberate-review | Decline cleanup | X | Duplicate |
| deliberate-review | Protect newly arrived work | S | Drift |
| project_triage | All four | K | |
| windows_upgrade | Recover a checkout after an upgrade; Return a retired checkout; Incomplete backup lacks the recovery key | R | Legacy recovery; no user-facing key |
| read-only-automation | Refuse unauthorized operations | S | Example becomes "moving to the Recycle Bin" |
| Other inventory features (add-root, discovery, search, refresh, project-grid, protected-locations, preview, project-settings, individual_folder, activity, release_hardening) | — | K or S | Fine as inventory. Squeaky vocabulary in `preview` gets replaced. |

**Accidental constraints and overly conservative decisions, quoted:**

1. "And a separate confirmation is required" for an exception the user did not select.
2. "When five minutes pass before I confirm".
3. "Given I have matching independent copies and a complete archive".
4. "When I submit the wrong confirmation phrase".
5. "And the first 32 have completed successfully / When I continue the review".
6. "When I approve an archive and skip the next".
7. "Then the entire folder is ineligible" and "neither the log nor the notes can move".
8. "Then the review shows 2 GB will move / And no space is expected back on that drive".
9. README: "Squeaky Clean still needs a local commit" and "Cleanup … unavailable for individual folders".
10. README: "Every file is included by default. Only eligible ignored build artifacts can be omitted, and only by checking their individual paths".

---

## Proposed scenarios

Conventions:
- Numbers in Examples are illustrative.
- *Verified generated output* means a folder whose every member the detector accounts for.
- *Private files* means secret-like names: `.env*`, keys, certificates, credential stores, local databases.

```gherkin
# proposed/clean_project.feature
@proposed
Feature: Clean a project
  As a developer short on disk space
  I want one cleanup that preselects what is safe to delete
  So that I reclaim space with a single decision

  Rule: Verified generated output is preselected and deleted with one confirmation

    Scenario: Clean a Rust project in one confirmation
      Given a Rust project has 2.1 GB of verified build output
      When I clean the project and confirm once
      Then the build output is deleted permanently
      And the source files and history are unchanged
      And I see that about 2.1 GB was reclaimed

    Scenario: Clean an uncommitted prototype without being asked to commit
      Given a Git project has no commits yet
      And it has verified installed dependencies
      When I open cleanup for the project
      Then the dependencies are preselected
      And nothing asks me to commit or push
      And my uncommitted source files remain after cleanup

    Scenario Outline: Clean verified dependencies in a project without Git
      Given a folder project without Git has <dependencies>
      When I clean the project and confirm once
      Then the <folder> folder is deleted
      And the files that describe those dependencies remain

      Examples:
        | dependencies                 | folder       |
        | installed npm packages       | node_modules |
        | a Python virtual environment | .venv        |

    Scenario: Clean a project on a different drive from the catalog
      Given a project with verified build output is on another local drive
      When I clean the project and confirm once
      Then the build output is deleted

  Rule: Ignored files are offered but never preselected, and private files are never offered

    Scenario: Ignored files need an explicit choice
      Given a project has an ignored log file and an ignored notes file
      When I open cleanup for the project
      Then both files are listed as other ignored files
      And neither is selected

    Scenario: Ignored files I choose remain recoverable
      Given I selected an ignored log file in the cleanup review
      When I confirm cleanup
      Then the log file is in the Recycle Bin
      And the result says it can be restored from the Recycle Bin

    Scenario Outline: Private files are never offered
      Given a project contains an ignored <private file>
      When I open cleanup for the project
      Then the file cannot be selected
      And I can see that it was kept because it may be private

      Examples:
        | private file      |
        | .env              |
        | private key       |
        | local database    |

  Rule: Unexpected content is protected without blocking the rest

    Scenario: A folder with an unrecognised file is explained
      Given a project has verified build output in two folders
      And one dependency folder contains a file the app does not recognise
      When I open cleanup for the project
      Then the folder with the unrecognised file is not selected
      And I can see which file it is and open its location
      And the other folder remains selected

    Scenario: Tracked source inside a build folder is never deleted
      Given a build folder contains a file under version control
      When I clean the project
      Then that file remains in place

    Scenario: A protected project is never cleaned
      Given I protected a project
      When I select it for cleanup
      Then nothing in it is offered
      And I see that the project is protected

  Rule: Changes during review are rechecked automatically

    Scenario: New work appears before I confirm
      Given I am reviewing verified build output in two folders
      And new work appears in one folder before I confirm
      When I confirm cleanup
      Then the unchanged folder is deleted
      And the changed folder stays in place with the reason shown
      And folders I unselected stay unselected

    Scenario: A review left open is still usable
      Given I opened cleanup and left it open for twenty minutes
      When I confirm cleanup
      Then the items that have not changed are deleted
      And I am not asked to review again

    Scenario: Leaving cleanup changes nothing
      Given I opened cleanup for a project
      When I close it without confirming
      Then every file stays in place


# proposed/clean_many_projects.feature
@proposed
Feature: Clean many projects at once
  As a developer with years of accumulated projects
  I want to clean a large selection with one review
  So that I do not repeat the same decision for every project

  Scenario: Clean 35 projects with one review and one confirmation
    Given I selected 35 projects
    And 33 of them have verified build output
    And 2 of them have nothing that can be cleaned
    When I review cleanup for the selection
    Then one summary shows the total to be reclaimed
    And the 2 projects are listed as not cleaned with their reasons
    And one confirmation cleans the 33 projects
    And I am never asked to type a code

  Scenario: A project that cannot be cleaned does not change how I confirm
    Given my selection includes a folder project with nothing to clean
    When I review cleanup for the selection
    Then I confirm the other projects with a single button

  Scenario: Partial failure continues and reports
    Given I confirmed cleanup of 10 projects
    And a running build locks one project's output
    When the cleanup finishes
    Then the other 9 projects are cleaned
    And the result names the locked project and why it was skipped
    And I can retry just that project

  Scenario: Finished projects leave the selection
    Given I cleaned a selection of 35 projects
    When the cleanup finishes
    Then only projects that still need my attention remain selected


# proposed/observations_drive_action.feature
@proposed
Feature: Observations lead to action
  As a developer looking for wasted space
  I want each observation to offer the obvious next step
  So that insight turns into reclaimed space without searching again

  Scenario: Reclaimable space is known without asking
    Given my catalog has finished its background checks
    When I open the library
    Then each project shows its reclaimable size
    And the sidebar shows the total reclaimable across all projects

  Scenario: An observation opens cleanup for exactly the projects it describes
    Given 12 projects untouched for six months hold 38 GB of verified build output
    When I choose that observation
    Then one cleanup review opens for those 12 projects

  Scenario: Completion reports reclaimed space
    Given I confirmed cleanup of several projects
    When the cleanup finishes
    Then I see the total space reclaimed
    And the cleanup appears in my activity history
    And detailed records are available without being shown by default

  Scenario: Timestamp changes alone are not reported as unsaved work
    Given a project's files were copied with new dates but unchanged contents
    When background checks finish
    Then the project is not listed as having unsaved work


# proposed/archive_project.feature
@proposed
Feature: Archive a project
  As a developer finished with a project
  I want a verified archive made with sensible defaults
  So that I can free space and still get the project back

  Scenario: Archive an old project with defaults
    Given an old project has source, history, uncommitted changes and build output
    When I archive it with the default choices
    Then a verified ZIP contains the source, history and uncommitted changes
    And regenerable build output and dependencies are left out
    And I see the ZIP size and where it was saved

  Scenario: Archive and remove the original after verification
    Given I chose to archive a project and remove the original
    When the archive is verified
    Then the original folder is in the Recycle Bin
    And I see the space reclaimed and how to restore the project

  Scenario: The original stays if verification fails
    Given I chose to archive a project and remove the original
    When the archive cannot be verified
    Then the original folder stays in place
    And I see why the archive failed

  Scenario: The original changes after archiving
    Given I chose to archive a project and remove the original
    When a file in the project changes after the ZIP was made
    Then the original folder stays in place
    And I am offered a new archive

  Scenario: Archive several projects with one decision
    Given I selected 20 old projects
    When I archive them with the default choices
    Then each project gets its own verified ZIP without further questions
    And any project that could not be archived is listed with its reason

  Scenario: Restore an archive
    Given I have a verified archive of a project whose original was removed
    When I restore it
    Then the project appears at its original location
    And it appears in my catalog again

  Scenario: Restore never overwrites
    Given a folder now occupies an archived project's original location
    When I restore the archive
    Then the existing folder is untouched
    And the project is restored next to it


# proposed/remove_duplicate.feature
@proposed
Feature: Remove duplicate copies
  As a developer with several copies of one repository
  I want to remove copies whose work is already in my preferred copy
  So that I recover space without losing unique work

  Scenario: Remove a copy whose work is all in the preferred copy
    Given I have two copies of a repository
    And my preferred copy contains every commit, branch and file of the other
    When I remove the other copy and confirm once
    Then that copy is in the Recycle Bin
    And my preferred copy is unchanged
    And no archive was required

  Scenario: Remove all redundant copies at once
    Given I have five copies of a repository and chose a preferred copy
    And three of the others contain nothing new
    When I remove the redundant copies
    Then the three copies are in the Recycle Bin
    And the copy with unique work remains with its reason shown

  Scenario Outline: Blocked removal explains the unique work
    Given the copy I want to remove has <unique work>
    When I ask to remove it
    Then the copy stays in place
    And I see "<explanation>"
    And I am offered to archive and remove it instead

    Examples:
      | unique work                              | explanation                                      |
      | uncommitted changes                      | 3 changed files exist only in this copy          |
      | a commit missing from the preferred copy | 1 commit exists only in this copy                |
      | a stash                                  | This copy has work set aside in a stash          |

  Scenario: An older copy that is behind can still be removed
    Given the copy I want to remove is several commits behind my preferred copy
    And it has no other unique work
    When I remove it and confirm once
    Then that copy is in the Recycle Bin

  Scenario: Build output in a duplicate does not block removal
    Given the copy I want to remove has verified build output
    And no other unique work
    When I remove it
    Then the copy and its build output are removed together

  Scenario: Ignored local files are offered, not silently blocking
    Given the copy I want to remove has an ignored settings file
    When I ask to remove it
    Then I see the settings file listed
    And I can copy it to my preferred copy or remove it with the copy


# proposed/recycle_bin_limits.feature
@proposed
Feature: Removal when the Recycle Bin cannot help
  As a developer removing large folders
  I want to know when an item cannot go to the Recycle Bin
  So that nothing is deleted permanently without my explicit choice

  Scenario: A folder too large for the Recycle Bin
    Given a project folder is larger than the Recycle Bin can hold
    And the project has no archive and no other copy
    When I ask to remove it
    Then I am told it would be deleted permanently
    And I must type the project's name to continue

  Scenario: A large folder that already has a verified archive
    Given a project folder is larger than the Recycle Bin can hold
    And the project has a verified archive
    When I ask to remove it
    Then I am told the archive will be the only copy
    And one confirmation removes the folder


# proposed/catalog_membership.feature
@proposed
Feature: Manage what is in the catalog
  As a developer curating my project list
  I want to hide a project without touching its files
  So that the catalog shows only projects I care about

  Scenario: Hide a discovered project
    Given a project was discovered in one of my locations
    When I hide it from the catalog
    Then it no longer appears in my results
    And its files are untouched
    And I can undo the change immediately

  Scenario: Bring a hidden project back
    Given I hid a discovered project
    When I show hidden projects for that location and unhide it
    Then the project appears in my results again


# proposed/legacy_quarantine.feature
@proposed @migration
Feature: Items quarantined by earlier versions
  As a developer upgrading from a version that used quarantine
  I want my previously quarantined items to stay recoverable
  So that retiring quarantine never loses my work

  Scenario: Earlier quarantined items are listed in activity
    Given an earlier version quarantined a checkout and some ignored files
    When I open activity after upgrading
    Then both are listed with their original locations and sizes

  Scenario: Restore an earlier quarantined item
    Given an earlier version quarantined a file whose original location is vacant
    When I restore it
    Then the file is back at its original location

  Scenario: Restoring never overwrites a replacement
    Given a different folder now occupies a quarantined checkout's original location
    When I restore the checkout
    Then the occupying folder is untouched
    And I can restore the checkout to a new location instead

  Scenario: Release earlier quarantined items to reclaim space
    Given earlier quarantined items use 2 GB of catalog storage
    When I release them and confirm once
    Then the 2 GB is no longer used by catalog storage
    And the items can be restored from the Recycle Bin
```

**Engineering invariants.** These stay outside product acceptance as an `@invariant` fixture suite: staged edits, lock changes, hard links, a late protect marker, a keeper change, refresh, replay, handle identity, link and junction no-follow, and protected locations. Each should have one scenario. They should stop being restated in every feature.
