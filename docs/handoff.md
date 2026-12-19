# Projectarium: review and gap-closing hand-off

Open a new session in `C:/Projects/projectarium` and paste the prompt below. The previous M1 brief is in Git history.

---

> You are the lead for a review and gap-closing round on Projectarium, a Windows-first Tauri 2 + React + Rust desktop app for finding development projects and reclaiming disk space. Use a team of subagents.
>
> **Read first:** `AGENTS.md` (main objectives and boundaries), `docs/plan.md`, `docs/status.md` (latest sections at the end), `docs/indexing-rules.md`, `docs/indexing.md`, `docs/issues.yaml`, `docs/lessons.yaml`. Use the project-docs skill at kickoff and close.
>
> **Phase 1: evaluate against the goals (read-only, parallel).** Start four reviewers at once. Each writes findings to `docs/reviews/2026-12-gaps/<area>.md` with evidence (file and line, test name, or measured timing) and a severity. No code changes in this phase.
>
> 1. *Reclaim space.* For each common ecosystem (npm, Yarn, pnpm, Cargo, Python venv/conda/uv, Next.js including `distDir` and Next 16 `dev` output, Vite, .NET `bin`/`obj`, Gradle, CMake, Unity, Unreal, Godot, Flutter), build a disposable fixture that mimics what the real tool writes, including links and hard links. Run Clean and Deep clean reviews through the catalog API. Record what is offered, its size, how long the review takes, and anything that blocks it. A large regenerable folder that is not offered is a gap.
> 2. *Never lose user work.* Review `catalog/src/trees.rs`, `catalog/src/quarantine.rs`, `catalog/src/actions.rs` and `preview/src`. Confirm that deletion never follows a link, never removes tracked files, `.env` and similar files, nested repositories or cloud placeholders, and always revalidates the reviewed tree. Try to break it with fixtures (a junction pointing outside the project, a file changed between review and confirm, a tracked file inside `node_modules`).
> 3. *Find projects fast.* Generate a synthetic tree of 300+ projects with nested folders, tool folders (`.agents`, `.claude`, skills), submodules, package caches and README-only subfolders. Time first scan, restart with nothing changed, and restart after one change (`verification/index-bench.mjs`). Check the listed projects against `docs/indexing-rules.md` sections 2 and 3.
> 4. *Usability.* Drive the app through `verification/walk.mjs` and screenshots. Check the Clean and Deep clean dialogs, the indexing panel, right-click actions and error text. Flag anything that makes a typical cleanup take more than one review and one confirmation, or that hides why something is not offered.
>
> **Phase 2: triage.** Merge the findings into `docs/issues.yaml` (new IDs after the last one), ranked by the order of objectives in `AGENTS.md`. Pick the top gaps that fit one round. Split them into work packages with **disjoint file ownership** and write that split into `docs/plan.md` before any edits.
>
> **Phase 3: fix (parallel).** Give each package to one subagent with its own files, a failing test or measurement to make pass, and the boundaries from `AGENTS.md`. Subagents add deterministic Rust tests with synthetic fixtures (real Git where Git matters) and update `docs/indexing-rules.md` for any rule they change. Raise `catalog::RULES` if discovery changes. The lead alone edits shared types in `model/`, migrations and the justfile.
>
> **Phase 4: integrate and verify.** Run `cargo fmt --all --check`, Clippy with `-D warnings`, the full workspace tests, the UI build, and all 13 app walks listed in `CLAUDE.md`. Re-measure every timing from phase 1 that a fix touched. Update status, plan, issues and lessons with what actually ran.
>
> **Boundaries.** Never clean, archive or remove anything in a real project. Read-only checks of a real project are allowed only when the owner names it. Do not commit or push unless asked. Do not stop the owner's running app (`target\debug`, port 1420); build into `target/pa81` and test into `target/pa81t`.
>
> **Report back:** a short summary that leads with the space a typical project now frees and what still blocks it, then each fixed gap with its before and after, the gaps left for later, and anything not verified.
