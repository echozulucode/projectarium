# Projectarium · PA-8.10 session prompt

Copy the text below into a new session in the Projectarium workspace.

---

Lead PA-8.10 for Projectarium, a Windows-first Tauri 2, React and Rust app. Help people find older development projects and reclaim the most space in one review and one confirmation. Keep their work safe, show saved results immediately and keep the desktop steady while background work runs. Use a team of subagents. Measure first, implement, then verify.

Read `AGENTS.md`, `docs/index.yaml`, the latest sections of `docs/plan.md` and `docs/status.md`, `docs/indexing-rules.md`, `docs/indexing.md`, `docs/contract.md`, `docs/issues.yaml` and `docs/lessons.yaml`. Use project-docs at kickoff and close and bdd-gherkin-feature-author for observable changes. Inspect staged, unstaged and untracked work and preserve it. Confirm disjoint ownership in the PA-8.10 plan before parallel edits. The lead owns shared types, migrations, the justfile and integration.

## First reproduce and measure

1. Trace startup, unchanged idle through a scheduled pass, a burst of writes, one nested edit, cleanup and restart. Follow watcher notifications through catalog, desktop listeners, activity, sizing and review warming. Record trigger counts, cache misses and reasons, directory walks, Git launches and wall time. Separate waiting from actual work. Use synthetic real-Git fixtures, a single checkout root, the 51-project bench and a 40,000-file dependency tree. Include a lost watcher event, offline change, external hard link and journal gap. Determine exactly when a cheap change check escalates.
2. Reproduce both panes moving in the native desktop. Capture coordinates of adjacent content through checking, Pause, Resume checks, changing percentages, completion and errors. Repeat at narrow and wide windows and increased text scale. The previous grid test missed these transitions.
3. Compare against PA-8.9 Windows debug results. Unchanged restart took 116 ms for 51 projects, one edit 290 ms and initial checks 11.1 s with 596 Git launches. Deep clean preparation for 35 projects took 8.7 s cold and 186 ms warm. Desktop Clean took 11.1 s to prepare and 75.9 s through completion. Confirmation alone launched 136 Git processes for four small projects in each mode. Run `just startup-speed`, `just inventory-speed`, `just review-speed` and `just confirmation-speed` serially for comparable results.

## Implement and verify

- **PA-I66 and PA-I67.** Immediately invalidate unsafe evidence and mark changed checkouts pending. Coalesce ordinary events until the next scheduled or manual scan. Avoid immediate activity, sizing or discovery loops after edits and cleanup. Update remaining estimates in the database from receipts once, including partial success and already absent folders. Keep failures and unchecked choices. Reconcile pending work across restart. Measure before choosing a slower cadence. Preserve explicit refresh, safe fallbacks and prompt protection against stale actions.
- **PA-I58.** Remove duplicate Git work within each live inspection. Retain independent final Git, identity, eligibility and tree checks. Stored estimates may be old. Never authorize deletion from a timestamp. Preserve whole generated folders, link boundaries, tracked files, protected data and database companions under the current rules. Recheck mixed absent selections, changed files, junctions and Windows path separators.
- **PA-I64.** Reserve space for the largest allowed controls and text in each state. Assert stable positions at fixed viewport and scale without clipping or hiding actions.
- **PA-I68.** Add one quick filter for older projects with the most potential space to reclaim. Use the configured inactivity threshold and saved Clean and Deep clean estimates. Sort largest first, show which scope the estimate represents and avoid double counting. Handle stale, unknown and blocked candidates explicitly. Opening the filter should start no reviews.
- **PA-I69.** Try focusing the right-clicked row and showing its details when the menu opens. Preserve checked batch members and make action scope clear. Verify keyboard invocation, dismissal and single versus batch behavior.

Use only disposable fixtures outside user roots for mutations. Only inspect a real project read-only when explicitly named by the owner. Never run project code or package managers on a user project. Keep evidence synthetic. Leave the owner’s app, `target/debug` and port 1420 alone. Build into `target/pa81` and test and lint into `target/pa81t`. Do not commit or push.

Run deterministic Rust and real-Git tests, formatting, all-target workspace Clippy with warnings denied, full workspace tests, UI and isolated desktop/CLI builds, all 13 walks from `CLAUDE.md` with `PA_FIXTURE_BIN=target/pa81/debug` and `just absent-check`. Add regression walks for both panes, scheduling, filter and menu. Update indexing rules for behavior changes and raise `catalog::RULES` if discovery changes. Repeat affected timings and validate project docs. Report space offered, remaining blockers, scan frequency, before/after timings, safety checks and anything unverified. Keep the next recommendation tied to measurements.
