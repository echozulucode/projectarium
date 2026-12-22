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
2. Run `just test`, the app walks and `just installer-check`. Use a clean Windows test user for installer verification.
3. Run `just bump <version>` if the version is not set yet, and commit. Wait for CI on `main`.
4. Optional but advised before the first release: run the **Release** workflow by hand (Actions → Release → Run workflow). It does the same build without a release. Install the artifact and try it.
5. Tag and push the tag. This starts the release build:

   ```powershell
   git tag -a v0.3.1 -m "Projectarium 0.3.1"
   git push origin v0.3.1
   ```

6. The workflow tests that commit again, rehearses install, upgrade and uninstall, and attaches the installer and its checksum to a **draft** release. Install the draft over your current copy, check the notes, then publish.

Never move a published tag. Fix forward with a new version.

## Installer

Projectarium uses the standard Tauri current-user NSIS installer, with small
[hooks](../packaging/tauri-hooks.nsh) to recognize an installed copy and block
uninstaller deletion of catalog data. Existing catalogs and archives can
contain the only copy of a project and must be backed up separately. The
older handwritten NSIS script and its interrupted-install fixtures are kept as
legacy evidence, not current release tests.

- *just package* bundles the desktop and CLI, with a SHA-256 sidecar in
  *target/packages*. It does not install anything.
- *just installer-check* downloads and checks the pinned public v0.3.0
  installer, then qualifies stock Tauri fresh setup, in-place */UPDATE* over
  the old package at a custom path, installed CLI, and uninstall. Use a clean
  Windows test user or CI; the fixture refuses to replace a known install.
- *just release-check* adds the suite and Authenticode rejection tests. A
  separately controlled feed rehearsal is needed for signed delivery. See
  the [updater release runbook](../packaging/updater-release.md).

**Signing is opt-in.** The official updater signature is separate from
Windows Authenticode. A Windows code-signing certificate is not configured
for public builds. The authorized signing machine can use *just package-signed*
with *PROJECTARIUM_SIGNER* (the exact certificate thumbprint), Windows SDK
SignTool and *PROJECTARIUM_TIMESTAMP* (approved HTTPS timestamp service).
Use only completed output and checksum under *target/signing-**. This does not
publish the installer.

**Clean-machine check.** Run *just qualification-kit* after building the local
candidate. Transfer the resulting ZIP to a disposable Windows x64 VM with
WebView2 and Git for Windows on PATH. Check its independently recorded hash,
disconnect networking, extract it and follow README.txt as a standard user.
A clean profile on the development host is not a substitute for that VM.
