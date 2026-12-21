# Projectarium agent instructions

Projectarium is a local desktop catalog for finding development projects and reclaiming disk space from them. Windows first; keep the Rust core portable. Begin with [the plan](docs/plan.md), [the status](docs/status.md), [the indexing rules](docs/indexing-rules.md) and [the hand-off](docs/handoff.md).

## Product goals

Projectarium helps one developer find every project on their drives and put each one in the right state with as little friction as zipping a folder by hand. If an action is more painful than File Explorer, people will use File Explorer instead.

The owner's three actions, in increasing depth:

- **Clean** frees space without removing everything. It deletes what tools recreate (`node_modules` from any package manager, Cargo `target`, Python environments, `.next` and other build and cache folders) and keeps logs, local data and anything else the developer made.
- **Deep clean** takes a project down to the bare minimum without deleting anything Git holds as source. Beyond Clean, it removes everything the project's own `.gitignore` matches, works before the first commit, and keeps tracked files, private files (`.env*`, keys, certificates) and nested repositories. Without Git, Deep clean is the same as Clean. Ignored files that are not build output go to the Recycle Bin.
- **Archive** puts a finished project away: Clean or Deep clean (the developer chooses), ZIP what remains into the archive folder, verify the ZIP, then delete the project folder. The ZIP holds the source as it was, not the tools' output: it leaves out `.git`, `.env*` and other secrets, `node_modules`, environments, caches and build folders on purpose, and says what it left out. Archiving should almost never fail: anything that cannot be stored is left out and reported, and only a real risk to the developer's work stops it, with a plain explanation and a next step.
- **The Archive section** lists the ZIPs in the archive folder, including ZIPs the developer drops in or moves out by hand, and lets them search file names across every ZIP, browse folders, preview text and save one file without unpacking the project.

Each action shows its size effect before it runs, in one review with one confirmation and no typed codes. Clean and Deep clean show both totals at once so the difference is visible.

## Main objectives

Judge every change against these, in this order:

1. **Reclaim space.** Clean must offer the large folders that tools recreate as whole folders, with their size, in one review and one confirmation. A review that offers nothing on a typical project is a bug, not a safe outcome.
2. **Never lose user work.** Source, tracked files, local data (`.env`, keys, databases), nested repositories and anything behind a link stay untouched by Clean and Deep clean. An archive is verified before the project folder is deleted. Caution belongs here, not on generated folders.
3. **Keep friction low.** Typical cases are one button. Errors are reserved for real risk to the developer's work, and every error says what happened and what to do next. A safe alternative (leave an item out, report it, continue with the rest) beats refusing the whole action.
4. **Find projects fast.** The list appears in seconds, restarts reuse saved results, and only real projects are listed (no tool folders, package caches or README-only subfolders). Project cards stay short and show state with compact marks rather than sentences.
5. **Stay quick on real trees.** Test against layouts real tools produce (pnpm junctions and hard links, Next.js 16 `dev` output, 40,000-file `node_modules`, multi-GB `target`), not only small synthetic folders.

## Boundaries

- Inventory is read-only against user projects. Index folder names, bounded root README and license text and local metadata, not arbitrary file contents. No network fetch, package install, repository code execution, remote assets, or telemetry during catalog operations.
- Never run a cleanup, archive, restore, or folder-removal action on a real project as part of development. Tests that mutate data must use disposable fixtures outside user roots. Read-only checks of a real project the owner names (listing names, timing a review) are allowed. Do not commit or push unless requested.
- The scan index is not authorization. The Rust action engine owns path validation, reviewed plans and revalidation before deletion; Tauri accepts typed IDs, not shell commands or caller-supplied deletion paths. Do not run package managers or force-clean commands on the user's tree.
- A recognized disposable folder (section 4 of the [indexing rules](docs/indexing-rules.md)) is deleted as one unit after revalidation. Inside it, a junction or symbolic link is removed as a link and its target is never entered; hard-linked files lose only this name. Cloud placeholders, tracked files and protected locations still stop the deletion. Outside such folders, tracked, unknown, linked, inaccessible and shared paths fail closed.
- Clean, Deep clean, Archive, and Remove Redundant Checkout are separate actions with separate review. Ignored status alone never makes a file disposable outside Deep clean; Deep clean keeps private names and sends ignored files that are not build output to the Recycle Bin.
- Keep all public fixtures synthetic. Do not copy real paths, raw remote URLs, README text, credentials, or local logs into tests, docs, screenshots or commits.

## Team and evidence

- The lead owns shared contracts, work-package gates and integration. Split file ownership before parallel work.
- Use the project-docs skill at kickoff and at every work-package or milestone close. Maintain docs/status.md, docs/plan.md, and the issue and lesson registers. Record what actually ran, fixture/platform, remaining risk and next gate; do not mark an acceptance test passed based only on a feature file.
- Use bdd-gherkin-feature-author for observable behavior. Scenarios describe the product goals above; when a goal changes, revise or retire the scenarios that contradict it. Link each test to the scenario it proves as described in [traceability](docs/traceability.md), and run `just trace` to list uncovered scenarios. Add deterministic Rust and real-Git fixture tests; UI and release gates must also exercise the user-facing entry points through `verification/walk.mjs`. Keep build and verification entry points in the justfile.
- When the owner reports something slow or empty, measure it first (read-only) on the layout that showed it, then fix the cause. Report the measured before and after.
- Raise `catalog::RULES` whenever discovery rules change, so each root is rescanned once.
