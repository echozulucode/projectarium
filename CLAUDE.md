@AGENTS.md

## Working notes for Claude

- Start from the product goals in AGENTS.md. In short: Clean frees space and keeps the developer's data; Deep clean leaves only what Git holds as source plus private files; Archive cleans, ZIPs the source without `.git`, secrets or tool output, verifies it and deletes the folder; the Archive section searches those ZIPs. Every action is one review, one button, and errors only for real risk, with a next step. When a request conflicts with a feature file, the owner's goal wins: revise the scenario.
- Trace scenarios to tests with `just trace` (see docs/traceability.md). New tests name their scenario.

- Build the UI with `npm --prefix ui run build`, then the app with `cargo build --locked --offline --target-dir target/pa81 -p desktop -p cli`.
- Use a separate target folder for tests and Clippy (`--target-dir target/pa81t`). Never set the `CARGO_TARGET_DIR` variable, and never stop the owner's running app in `target\debug` (it holds port 1420).
- App walks: `PA_FIXTURE_BIN=target/pa81/debug node verification/walk.mjs <flag>`. The full set is `--desktop --native`, `--output-sizes`, `--actions`, `--recommended`, `--retry-root`, `--history`, `--archive`, `--individual`, `--relink`, `--python-cleanup`, `--cargo-cleanup`, `--dependency-cleanup` and `--continuity`. Run them after any UI or cleanup change.
- Check docs with `pwsh -NoProfile -File <project-docs skill>/scripts/validate-docs.ps1 -Root .` (PowerShell 7).
- Junction fixtures on Windows: `cmd /C mklink /J <link> <target>` with backslash paths.
