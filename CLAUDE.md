@AGENTS.md

## Working notes for Claude

- Build the UI with `npm --prefix ui run build`, then the app with `cargo build --locked --offline --target-dir target/pa81 -p desktop -p cli`.
- Use a separate target folder for tests and Clippy (`--target-dir target/pa81t`). Never set the `CARGO_TARGET_DIR` variable, and never stop the owner's running app in `target\debug` (it holds port 1420).
- App walks: `PA_FIXTURE_BIN=target/pa81/debug node verification/walk.mjs <flag>`. The full set is `--desktop --native`, `--output-sizes`, `--actions`, `--recommended`, `--retry-root`, `--history`, `--archive`, `--individual`, `--relink`, `--python-cleanup`, `--cargo-cleanup`, `--dependency-cleanup` and `--continuity`. Run them after any UI or cleanup change.
- Check docs with `pwsh -NoProfile -File <project-docs skill>/scripts/validate-docs.ps1 -Root .` (PowerShell 7).
- Junction fixtures on Windows: `cmd /C mklink /J <link> <target>` with backslash paths.
