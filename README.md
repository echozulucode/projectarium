# Projectarium

Find every development project on your drives and put each one in the right state: cleaned, deep cleaned, or archived and out of the way. A local Windows desktop app with a command line and an MCP server. Catalog and cleanup operations work offline and have no telemetry. The updater checks GitHub quietly at startup and when you request an update check. It does not download or install updates without your choice.

- **Clean** frees space without losing anything you made. It deletes what tools recreate (`node_modules`, Cargo `target`, Python environments, `.next`, build and cache folders) and keeps source, logs, local data and private files.
- **Deep clean** also removes everything the project's own `.gitignore` matches. Tracked files, private files (`.env*`, keys, certificates), databases and nested repositories stay. Ignored files that are not build output go to the Recycle Bin.
- **Archive** packs what remains into a ZIP, extracts and checks the ZIP, then deletes the project folder. The ZIP leaves out `.git`, private files and anything a tool recreates, and lists what it left out.
- **The Archive section** searches file names across all your archived ZIPs, previews text and saves one file without unpacking the project.

[Download for Windows x64](https://github.com/echozulucode/projectarium/releases/latest) · [Installation](#install) · [Changelog](CHANGELOG.md)

Every action opens one review with its size, and runs on one confirmation. Confirmed cleanups run in the background; check progress and receipts in the cleanup panel.

## Screenshots

The screenshots show disposable example projects and archives.

**Project catalog:** browse indexed Git repositories and see how much space they use.

![Projectarium catalog with four example Git repositories, build output sizes, and a selected project's Git activity](docs/screenshots/catalog.png)

**Cleanup review:** check what will be removed and how much space can be reclaimed before confirming.

![Cleanup review for the Lunar and Co. fixture, with Clean and Deep clean options and a size estimate](docs/screenshots/cleanup-review.png)

**Archive browser:** search file names across ZIPs and preview a match without unpacking the entire archive.

![Archive browser showing a log file found in a ZIP and its text preview](docs/screenshots/archive-browser.png)

## Install

You need Windows 10 or 11 (x64), [Git for Windows](https://git-scm.com/download/win) on PATH, and the WebView2 runtime, which Windows 11 includes.

Download `Projectarium-<version>-x64-setup.exe` from [Releases](https://github.com/echozulucode/projectarium/releases/latest) and run it. It installs for the current user, without an administrator prompt, and adds a Start menu shortcut. The installer does not have a Windows code-signing certificate. If SmartScreen warns, confirm the installer came from this GitHub release and compare its SHA-256 with the accompanying checksum before continuing.

**To upgrade**, open **Settings → Check for updates** in v0.3.0 or newer. Choose **Install** when ready. In v0.4.0 and newer, the update waits for confirmed cleanups, closes Projectarium, and starts passive setup; it reopens after setup. If updating from an older version, reopen manually if needed. Updates do not download or install without your choice. If the in-app update is unavailable, close Projectarium and run the new installer over the old one. Your catalog, archives, and settings live outside the program folder.

**To uninstall**, use Windows Settings → Apps. Your project list, archives and settings stay.

### Your data

The catalog, settings, and default archive location live in `%LOCALAPPDATA%\com.echozed.projectarium`, or the folder named by `PROJECTARIUM_HOME`. It includes `Archives`, which may hold **the only copy** of a project you archived. Back that folder up, and keep it private:

- ZIPs are not encrypted.
- When Archive deletes a project folder, its private files (`.env`, keys) are saved unencrypted in a `private` folder beside the ZIP.
- `origin.key` is needed to recover checkouts you set aside as redundant. Keep it in the same backup.

## Use it

1. **Add a root**: a folder that holds your projects. Git repositories appear in seconds; sizes and activity fill in afterwards. To also list folders without Git, open **Root settings** and include standalone folder projects. **Add project** lists one exact folder.
2. **Find what to act on**: search, or use the sidebar views for older projects, the most space and duplicates of the same Git origin.
3. **Right-click a project**, or select several, and choose cleanup or **Archive**.

In the archive dialog, Deep clean and deleting the folder are the defaults. The folder is kept, and the dialog says why, when something in it could not go into the ZIP and would be lost. If you have commits you have not pushed, or stashes, the dialog says so and keeps the folder unless you choose otherwise, because the ZIP holds files and not Git history. Choose **Exact copy** to keep `.git` in the ZIP.

An empty file named `.projectarium-keep` in a project or a parent folder blocks cleanup beneath it.

Cleaning and archiving need a local NTFS drive. Folders managed by a sync service are listed but not changed.

## Command line and MCP

`projectarium.exe` sits next to the desktop executable in whichever folder you installed to. It reads the same catalog, prints JSON and never changes a project. Open PowerShell in that install folder, or set the full path to the CLI below.

```powershell
$pa = ".\projectarium.exe"
& $pa --help
& $pa add 'D:\Example Library' --folders --nested
& $pa scan
& $pa search 'lunar'
```

For an MCP client, run it over stdio with `mcp --root ROOT_ID`, repeating `--root` for more roots (`projectarium roots` lists the IDs). The five tools are read-only and see only those roots. Project names come from your disk: treat them as untrusted text.

## Help and feedback

- [Latest Windows download](https://github.com/echozulucode/projectarium/releases/latest) and [release history](CHANGELOG.md)
- [Report an issue](https://github.com/echozulucode/projectarium/issues): include the Projectarium version, Windows version, and steps to reproduce. Redact local paths, remote URLs, and private project details before sharing screenshots or logs.
- [Security information](https://github.com/echozulucode/projectarium/security)

## Build from source

You need the Rust MSVC toolchain (the version in `rust-toolchain.toml` installs itself), Visual Studio C++ build tools, Node 24, PowerShell 7 and [just](https://just.systems).

```powershell
just setup      # install UI packages once
just dev        # run with live reload (needs the Tauri 2 CLI)
just test       # formatting, Clippy and tests
just package    # build the installer into target/packages (needs NSIS 3)
```

See [development](docs/development.md) for the app walks, the installer checks and how to release. Behavior is described in [features](features), the rules for what may be deleted in [indexing rules](docs/indexing-rules.md) and progress in [status](docs/status.md).

## License

[MIT](LICENSE) © 2026 Eric Zimmerman
