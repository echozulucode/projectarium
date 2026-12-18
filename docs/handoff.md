> Historical M1 brief, completed. See [current status](status.md) before starting any new work.

# Projectarium: implementation session handoff

Open a new Codex session in C:/Projects/projectarium and paste:

> Implement Projectarium M1 (PA-1.1 through PA-1.3) using a team of subagents. Read AGENTS.md and docs/plan.md first. The deliverable is a working Windows-first desktop project catalog plus a read-only CLI, not a cleanup executor. Start with a short contract note and Gherkin acceptance scenarios, then run independently owned packages concurrently. You are the lead: integrate, verify with the actual UI/CLI, and use the project-docs skill to update status, plan, issues and lessons after each completed package or milestone. Never modify real project roots, sync to a remote, or implement M2+ during this session. Test everything that writes with disposable fixtures. Report any Windows installer or UI verification not actually run.

## Team assignments and interface freeze

| Role | Owns | First assignment |
| --- | --- | --- |
| Lead / integrator | Workspace, shared DTOs and schema contract, interfaces, CI/justfile, docs | Specify identity, root ancestry/ignore semantics, progress/cancellation, errors and fixture expectations; lock files before fan-out |
| Discovery / Git | Discovery and Git adapter crate and fixtures | PA-1.1: validate marker, exclude ignored reference clones, distinguish nested repo/submodule/worktree, handle README-only opt-in |
| Storage / search | Index crate, migrations, search and refresh tests | PA-1.2: SQLite metadata/FTS, stale generations and bounded metadata refresh, in-place force-refresh fixture |
| Desktop / CLI | Tauri commands, frontend and read-only CLI | PA-1.3: browse/search/filter/read, select configured roots, cancel/retry scan; UI consumes agreed DTOs, no generic filesystem commands |
| Verification (independent) | Gherkin and end-to-end fixtures, review notes | Exercise paths with spaces/Unicode, ignored nested clones under overlapping roots, offline/cancel state, README-only false positives and shell-free paths; ensure source fixture hashes unchanged |

If an agent is unavailable, the lead takes its package after other owners finish; do not let agents edit shared code concurrently. Operate in separate copies/worktrees or under a strict path-ownership agreement. Lead alone integrates lockfiles and migrations. A specialist may review another package without editing it.

Suggested shared types: RootId, CheckoutId, ProjectSummary, DiscoveryKind, Observation<T> (value, evidence, checked time and confidence), IndexGeneration, ScanEvent, ScanOutcome. Suggested later types: CleanupPlan, PlannedAction, Blocker, ActionReceipt. Keep activity distinct from destructive eligibility. Agree method signatures and JSON before branching; use synthetic DTO fixtures so UI work does not need a complete scanner.

## M1 walk-through and gates

1. Add two disposable roots, with an ordinary Git repo, one linked worktree, a README-only project, and an ignored nested reference clone. They are fixture inputs, not real user repositories. Search a partial folder name and a README word; title/path hits rank ahead of body-only hits. Open the detail and follow deliberately safe local navigation.
2. Edit one README, rename a project, add another; incremental/manual refresh reconciles without rereading every README. Simulate canceled and unavailable roots without losing known rows or presenting false freshness. Include same-size/same-mtime force refresh.
3. Read-only CLI and Desktop agree on project identities and candidate list. License states distinguish absent from unknown; copy/clone mtimes never pass as known human activity. Capture benchmark counters, test invocation/results and OS.
4. Lead completes docs and hands back status, run commands, any unverified platform claims, and the next decision: start M2 preview, not M3 deletion. No new session has been started by this handoff itself.

