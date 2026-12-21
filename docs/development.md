---
type: reference
---
# Development, verification and release

Start with the [README](../README.md) for prerequisites. Use disposable projects and a separate `PROJECTARIUM_HOME` for anything that changes files.

## Verify

- `just test` runs formatting, Clippy and the Rust tests; `just core` runs the portable packages.
- `just walk` checks the CLI. The full set of app walks is listed in [CLAUDE.md](../CLAUDE.md) and drives the real desktop window. Use an unlocked English Windows desktop.
- `just verify` runs everything, including the native picker, Explorer and the benchmark.
- `just audit` checks both dependency locks. Check warning identities against their source. The local workspace crate `model` shares a name with an unrelated registry crate. For GTK updates, check `cargo tree --locked --target x86_64-unknown-linux-gnu -i glib` even on Windows. Run the desktop walks after compiling so Windows can replace the executable between builds.
- `just trace` lists scenarios without a test. See [traceability](traceability.md).

## Release

One version covers every crate, the desktop and the installer. `just bump` changes it in `Cargo.toml` and `desktop/tauri.conf.json`.

1. Add a `## <version>` section to [CHANGELOG.md](../CHANGELOG.md). The release notes are taken from it.
2. Run `just test`, the app walks and `just installer-check`. Run `just release-check` when the retained 0.2.0 installer is on this machine.
3. Run `just bump <version>` if the version is not set yet, and commit. Wait for CI on `main`.
4. Optional but advised before the first release: run the **Release** workflow by hand (Actions → Release → Run workflow). It does the same build without a release. Install the artifact and try it.
5. Tag and push the tag. This starts the release build:

   ```powershell
   git tag -a v0.3.0 -m "Projectarium 0.3.0"
   git push origin v0.3.0
   ```

6. The workflow tests that commit again, rehearses install, upgrade and uninstall, and attaches the installer and its checksum to a **draft** release. Install the draft over your current copy, check the notes, then publish.

Never move a published tag. Fix forward with a new version.

## Installer

`packaging/windows.nsi` is our own script rather than Tauri's bundle on purpose: Tauri's uninstaller offers to delete the application data folder, and that folder holds the archives, which may be the only copy of a project. Ours never touches it. It also replaces files in stages and refuses unknown files, downgrades and a running app.

- `just package` builds the installer in `target/packages` with a SHA-256 sidecar.
- `just installer-check` builds a synthetic 0.1.0 baseline and the current version from the same source, then exercises install, refusals, upgrade, uninstall, the wizard and recovery on disposable data. The shortcut check is skipped when Projectarium is installed for the current user.
- `/NOSHORTCUT` installs without the Start menu shortcut and the Installed apps entry. All other checks use it.
- A silent install needs an explicit destination: `/S /D=C:\path`, unquoted and last.

### Qualify a Windows candidate

Run `just release-check` on an interactive Windows desktop with PowerShell 7.4 or newer. Keep the original 0.2.0 installer and checksum in `target/packages` as `Projectarium-0.2.0-x64-setup.exe` and the adjacent `.sha256`. The test checks the recorded hashes in verification/retained.mjs. Rebuilding the baseline cannot substitute for retaining that artifact. The check runs local signing refusals, wizard and isolated first launch, three interrupted upgrades, and both normal and interrupted recovery using the installed application. The interruption builds in `target/fault-fixtures` are deliberately broken test tools. Never distribute them.

**Signing is opt-in.** The unsigned local build cannot pass the publisher check. On the authorized signing machine, use PowerShell 7.4+, x64 Windows SDK SignTool and a trusted code-signing certificate with its private key in CurrentUser/My. Set `PROJECTARIUM_SIGNER` to its exact 40-hex thumbprint and `PROJECTARIUM_TIMESTAMP` to the approved HTTPS RFC 3161 service. Run `just package-signed`. This command contacts the timestamp service and can use Windows trust services. It requires SHA-256 signatures and timestamps for the desktop, CLI, uninstaller and installer, then installs a disposable copy and verifies the delivered executables. Use only the completed output with its checksum under the unique target/signing-* directory. Discard failed outputs. There is no publishing step.

**Clean-machine check.** Run `just qualification-kit` after building the local candidate. For a completed signed build run `pwsh -File packaging/qualification-kit.ps1 -Setup <signed-setup-path>` instead. Transfer the resulting Windows-check ZIP to a disposable Windows x64 VM with WebView2 and Git for Windows on PATH. Verify the ZIP against the independently recorded hash, disconnect networking, extract it and follow README.txt as a standard user. Record the VM image and script output. A clean profile on the development host alone cannot establish clean-machine compatibility.
