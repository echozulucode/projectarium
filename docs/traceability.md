# Scenario to test traceability

Every scenario in `features/` should be proved by at least one automated test, and every test that proves observable behavior should say which scenario it proves. This page defines how, and records the state on 2026-12-21.

## Convention

A test names its scenario in a marker comment directly above it. The file name and the exact scenario title are the key, so a renamed scenario shows up as a broken marker instead of silently losing coverage.

```rust
// scenario: archive.feature: Secrets stay out of the archive
#[test]
fn secret_files_stay_out_of_the_archive() { /* ... */ }
```

- One test may carry several markers, and one scenario may be proved by several tests (an engine test plus a walk).
- The same marker works in `verification/*.mjs` above a walk function, for UI scenarios proved through the app.
- A Scenario Outline is one scenario; its examples need no separate markers.
- Markers go on Rust integration tests, Rust unit tests and walks alike. Unit tests that only check a helper need no marker.

## Tags that change what counts

| Tag | Meaning | Counted as untraced |
| --- | --- | --- |
| `@wip` | The owner's goal, ahead of the product. | No. The report lists `@wip` scenarios that have gained tests, so the tag can be dropped. |
| `@manual` | Checked by hand (installer, signing). | No. |
| `@legacy` | Behavior kept for older data, no longer offered in the desktop. | No. |
| `@pa_x_y`, `@PA-Ixx` | Work package or issue that introduced the scenario. | Yes. |

Work-package tags are currently written two ways (`@pa_7_4` and `@PA-I66`). New scenarios should use lowercase with hyphens (`@pa-8-10`, `@pa-i66`), as the BDD skill recommends; existing tags can be renamed in one pass when convenient.

## Running it

```powershell
just trace               # summary per feature and broken markers
just trace --untraced    # also list every untraced scenario
just trace --suggest     # also propose likely tests by name, to seed markers
just trace --strict      # fail when a scenario other than @wip, @manual or @legacy is untraced
just trace --json        # full matrix
```

The script (`verification/trace.mjs`) only reads files. It exits 1 when a marker names a scenario that does not exist. Run it after editing a feature file. Once the markers are seeded, add `--strict` to the release gate.

## State on 2026-12-21

277 scenarios in 37 feature files, about 290 Rust tests and 30 walk flags. Three archive tests name their scenario; the rest are untraced. The link today is informal: work-package tags in features, `trace_link` in `docs/issues.yaml` and prose in `docs/plan.md` and `docs/status.md`.

`--suggest` finds a confident name match for only some scenarios (for example `secret_files_stay_out_of_the_archive` for "Secrets stay out of the archive"), so seeding needs a reading pass per feature, not a bulk rename.

## Proposed rollout

1. Seed markers feature by feature, starting with the goal features: archive, Deep clean (`squeaky.feature`), recommended cleanup, artifact folders, clean many projects and the archive section. Each pass reads the scenario, finds the test that proves it, and adds the marker; a scenario with no test gets an issue or a new test.
2. Add markers above the walk functions in `verification/walk.mjs` for the UI scenarios (context menu, stable panes, most space, folder menu).
3. Add `just trace` to the docs check at each work-package close, and record the traced count in `docs/status.md`.
4. After the goal features are seeded, add `--strict` to the release gate so a new scenario cannot land without a test.

## Feature alignment review, 2026-12-21

Reviewed against the product goals in AGENTS.md with the bdd-gherkin-feature-author skill.

### Misaligned, revised

| File | Scenario | Conflict with the goals | Revision |
| --- | --- | --- | --- |
| archive.feature | Local work survives a round trip | Archive kept the original and matched Git state; the goal deletes the folder and leaves `.git` out. | Rewritten as four rules: what the ZIP holds, delete only after verify, rarely fail, stay findable. New goal scenarios tagged `@wip`. |
| archive.feature | Explicit artifact exception | The developer picked omissions by hand; the goal omits tool output automatically. | Replaced by "Tool output and Git metadata are left out on purpose". |
| keeper_review.feature | Check storage after archiving; Check the cost of keeping a ZIP | Assumed the original stays beside the ZIP. | Rewritten to show space reclaimed and ZIP size; `@wip`. |
| keeper_review.feature | Check storage after cleanup; Know what moving output will do | Cleanup into quarantine is no longer offered. | Removed; replaced by the archive drive estimate. |
| routine_build_cleanup.feature | Recover both versions of a draft | Needed the Git index inside the archive. | Removed. "Save work before its first commit" now expects the latest source in the ZIP. |
| individual_folder.feature | Preserve artwork without moving the original | Archive no longer leaves the original. | Now "Archive an artwork folder" with a restore check. |
| deliberate-review.feature | Preserve an edited copy; Protect newly arrived work | Original stays; quarantine. | Rewritten for archive review and cleanup revalidation. |
| relink_cleanup.feature | Preserve a changed tree | Quarantine. | Now a confirmed cleanup. |
| recommended_cleanup.feature | An exception needs attention | Asked for a separate confirmation; goal is one confirmation with the uncertain folder under Not cleaned. | Rewritten. |
| recommended_cleanup.feature | Preserve ignored work | Said Deep clean (Squeaky Clean) needs manual selection; Deep clean preselects everything. | Rewritten as Clean leaving ignored scratch to Deep clean. |
| recommended_cleanup.feature | Verify a supported layout | ABI and target names in scenario text. | Examples reworded in domain language. |
| removal.feature | A confirmation cannot be reused; A confirmation expires | Typed phrase and a fixed five-minute window; owner wants no typed codes anywhere. | Reworded; "Retiring a checkout needs no typed code" added as `@wip` (the desktop still asks for a phrase). |
| squeaky.feature | Recycle ignored files in several folders together | Two When steps. | Split in two. Narrative updated; "Without Git, Deep clean is the same as Clean" added. |
| clean_many_projects.feature | (new) See what Deep clean adds before choosing | Goal: both totals at once and the difference visible. | Added as `@wip`. |
| quarantine.feature | whole file | Desktop no longer quarantines cleanup output. | Tagged `@legacy` with a note. |

### Aligned, not changed

archive_shelf, artifact_folders, cleanup_estimates, most_space, scheduled_checks, stable_panes, context_menu_focus, indexing, discovery, search, license_detection, readme_preview, add-root, refresh, observations, activity, activity-review, large-catalog, project_triage, project-grid, project-settings, protected-locations, read-only-automation, release_hardening, windows_upgrade.

### Style debt left for a later pass

- Perspective mixes "I", "the developer" and "a developer", sometimes in one file (squeaky, artifact_folders, clean_many_projects). The skill prefers one third-person actor.
- Four files have no As / I want / So that narrative: activity-review, add-root, project_triage and release_hardening.
- Tag style is mixed, as noted above.
- `squeaky.feature` keeps its name until PA-8.3 so references stay stable; it should become `deep_clean.feature`.
- `indexing.feature` has 27 scenarios; it would read better split by Rule (first scan, restarts, reindex, what is a project).
