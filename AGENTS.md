# Projectarium agent instructions

Projectarium is a local desktop catalog for finding development projects and making informed decisions about disk space. Windows first; keep the Rust core portable. Begin with [the plan](docs/plan.md) and [the team handoff](docs/handoff.md).

## Boundaries

- Inventory is read-only against user projects. Index folder names, bounded root README text and local metadata, not arbitrary file contents. No network fetch, package install, repository code execution, remote assets, or telemetry during catalog operations.
- Never run a cleanup, archive, restore, or folder-removal action on a real project as part of development. Tests that mutate data must use disposable fixtures outside user roots. Real-root performance checks, if authorized, are read-only. Do not commit or push unless requested.
- The scan index is not authorization. The Rust action engine owns path validation, immutable reviewed plans and revalidation; Tauri accepts typed IDs, not arbitrary shell commands or a caller-supplied deletion path. Do not use force-clean flags on the user's tree. Tracked, unknown, linked, inaccessible, and shared paths fail closed as specified in the plan.
- Ordinary cleanup, Squeaky Clean, Archive, and Remove Redundant Checkout are separate actions with separate review. Never use timestamps, ignored status, or local remote-tracking refs alone as proof that something can be discarded.
- Keep all public fixtures synthetic. Do not copy real paths, raw remote URLs, README text, credentials, or local logs into tests, docs, screenshots or commits.

## Team and evidence

- The lead owns shared contracts, work-package gates and integration. Split file ownership before parallel work. Do not implement a later destructive capability before its previous gate passes.
- Use the project-docs skill at kickoff and at every work-package or milestone close. Maintain docs/status.md, docs/plan.md, and the issue and lesson registers. Record what actually ran, fixture/platform, remaining risk and next gate; do not mark an acceptance test passed based only on a feature file.
- Use bdd-gherkin-feature-author for observable behavior. Add deterministic Rust and real-Git fixture tests; UI and release gates must also exercise the user-facing entry points. Keep build and verification entry points in a justfile.
