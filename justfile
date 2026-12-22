set windows-shell := ["pwsh", "-NoProfile", "-Command"]

default:
    just --list

setup:
    npm --prefix ui ci --no-audit --no-fund

frontend:
    npm --prefix ui run build

build: frontend
    cargo build --locked -p desktop -p cli

dev:
    cd desktop && cargo tauri dev

desktop: build
    cargo run --locked -p desktop

cli:
    cargo build --locked -p cli
    cargo run --locked --quiet -p cli -- --help

core:
    cargo test --locked -p model -p discovery -p index -p catalog -p cli -p activity -p preview

test: frontend
    cargo fmt --all -- --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
    cargo test --locked --workspace

walk: build
    node verification/walk.mjs

ui-check: build
    node verification/walk.mjs --desktop

native-check: build
    node verification/walk.mjs --desktop --native

benchmark:
    cargo test --locked -p catalog --test benchmark -- --ignored --nocapture

# Time discovery and background checks on a disposable synthetic tree.
index-bench: build
    node verification/index-bench.mjs --index

review-speed: frontend
    cargo build --locked --offline --target-dir target/pa81 -p desktop -p cli
    $env:PA_FIXTURE_BIN='target/pa81/debug'; node verification/walk.mjs --actions --review-speed

action-check: build
    node verification/walk.mjs --actions
    node verification/walk.mjs --recommended
    node verification/walk.mjs --cargo-cleanup
    node verification/walk.mjs --python-cleanup
    node verification/walk.mjs --dependency-cleanup
    node --test verification/space.mjs

archive-check: build
    node verification/walk.mjs --archive

output-check: build
    node verification/walk.mjs --output-sizes
    node verification/walk.mjs --recommended

continuity-check: build
    node --test verification/continuity.mjs
    node verification/walk.mjs --retry-root
    node verification/walk.mjs --continuity

history-check: build
    node verification/walk.mjs --history

productivity-check: observations-check continuity-check history-check
    node verification/walk.mjs --output-sizes
    node verification/walk.mjs --empty-root
    node verification/walk.mjs --unique

observations-check: build
    node verification/walk.mjs --observations

removal-check: build
    node verification/walk.mjs --removal

triage-check: build
    node --experimental-strip-types verification/triage.mjs
    node --test verification/space.mjs
    node verification/walk.mjs --triage
    node verification/walk.mjs --keepers

individual-check: build
    node verification/walk.mjs --individual

python-check: build
    node verification/walk.mjs --python-cleanup

relink-check: build
    node verification/walk.mjs --relink
    node verification/walk.mjs --dependency-cleanup
    node verification/walk.mjs --cargo-cleanup

verify: test native-check action-check archive-check productivity-check removal-check triage-check individual-check relink-check benchmark

package: frontend
    pwsh -NoProfile -File packaging/build.ps1

package-signed: frontend
    pwsh -NoProfile -File packaging/build.ps1 -Signed

qualification-kit:
    pwsh -NoProfile -File packaging/qualification-kit.ps1 -Setup "target/packages/Projectarium-$((Get-Content desktop/tauri.conf.json -Raw | ConvertFrom-Json).version)-x64-setup.exe"

# Set the version everywhere, e.g. `just bump minor` or `just bump 0.4.0 --tag`.
bump *ARGS:
    node packaging/version.mjs {{ARGS}}

# Verify the version files and changelog agree with a version or tag.
check-version VERSION:
    node packaging/version.mjs --check {{VERSION}}

# Known vulnerabilities in the locked dependencies (needs cargo-audit).
audit:
    cargo audit
    npm --prefix ui audit

release-check: package
    pwsh -NoProfile -File verification/signing.ps1
    pwsh -NoProfile -File verification/wizard.ps1
    pwsh -NoProfile -File verification/host-smoke.ps1
    node verification/interruption.mjs
    node verification/walk.mjs --retained
    node verification/walk.mjs --interrupted

installer-check: frontend
    pwsh -NoProfile -File packaging/build.ps1 -Rehearse
    node verification/installer.mjs
    pwsh -NoProfile -File verification/wizard.ps1
    node verification/walk.mjs --upgrade

evidence:
    cargo test --locked -p activity -p preview -p catalog

git-scale:
    cargo test --locked -p catalog --test git_scale -- --ignored --nocapture

desktop-scale: build
    node verification/scale.mjs

git-calls:
    cargo test --locked -p activity --test local compare_git_calls -- --ignored --test-threads=1 --nocapture

scale: git-calls git-scale desktop-scale

inventory-speed:
    cargo test --locked --offline --target-dir target/pa81t -p catalog --test inventory inventory_speed -- --ignored --nocapture --test-threads=1

absent-check: frontend
    cargo build --locked --offline --target-dir target/pa81 -p desktop -p cli
    $env:PA_FIXTURE_BIN='target/pa81/debug'; node verification/walk.mjs --dependency-cleanup --already-absent

startup-speed:
    cargo build --locked --offline --target-dir target/pa81 -p cli
    $env:PA_FIXTURE_BIN='target/pa81/debug'; node verification/index-bench.mjs --repos 40 --index --catch-up

confirmation-speed:
    cargo test --locked --offline --target-dir target/pa81t -p catalog --test inventory confirmation_speed -- --ignored --nocapture --test-threads=1

# PA-8.10: scheduled checks, stable panes, Most space filter and context menu.
schedule-check:
    cargo test --locked --offline --target-dir target/pa81t -p catalog --test schedule --test startup

schedule-speed:
    cargo test --locked --offline --target-dir target/pa81t -p catalog --test schedule -- --ignored --nocapture --test-threads=1

desktop-stability: frontend
    cargo build --locked --offline --target-dir target/pa81 -p desktop -p cli
    node --test verification/potential.mjs
    $env:PA_FIXTURE_BIN='target/pa81/debug'; node verification/walk.mjs --pane-stability
    $env:PA_FIXTURE_BIN='target/pa81/debug'; node verification/walk.mjs --space-filter
    $env:PA_FIXTURE_BIN='target/pa81/debug'; node verification/walk.mjs --context-menu
    $env:PA_FIXTURE_BIN='target/pa81/debug'; node verification/walk.mjs --schedule

# PA-I72: read-only sweep of the owner's configured roots through a throwaway
# catalog; prints space offered and every block by reason. Takes about an hour
# on a 300-project library. The output file names real projects: keep it local.
library-sweep:
    cargo test --locked --offline --target-dir target/pa81t -p catalog --test library_sweep -- --ignored --nocapture

# PA-I72: regression tests for the false alarms the sweep found.
false-alarm-check:
    cargo test --locked --offline --target-dir target/pa81t -p catalog --test cleanup_flow nested_checkout stale_git packaged_certificates deep_clean_beyond tool_marked shallow_clones

# Scenario-to-test traceability, read-only. See docs/traceability.md.
trace *ARGS:
    node verification/trace.mjs {{ARGS}}


updater-key:
    pwsh -NoProfile -File packaging/updater-key.ps1

updater-sign:
    pwsh -NoProfile -File packaging/sign-updater.ps1
