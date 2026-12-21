# Projectarium

Find every development project on your drives and put each one in the right state: cleaned, deep cleaned, or archived and out of the way. A local Windows desktop app with a command line and an MCP server. It works offline, sends nothing anywhere and has no telemetry.

- **Clean** frees space without losing anything you made. It deletes what tools recreate (`node_modules`, Cargo `target`, Python environments, `.next`, build and cache folders) and keeps source, logs, local data and private files.
- **Deep clean** also removes everything the project's own `.gitignore` matches. Tracked files, private files (`.env*`, keys, certificates), databases and nested repositories stay. Ignored files that are not build output go to the Recycle Bin.
- **Archive** packs what remains into a ZIP, extracts and checks the ZIP, then deletes the project folder. The ZIP leaves out `.git`, private files and anything a tool recreates, and lists what it left out.
- **The Archive section** searches file names across all your archived ZIPs, previews text and saves one file without unpacking the project.

Every action opens one review with its size, and runs on one confirmation.

## Install

You need Windows 10 or 11 (x64), [Git for Windows](https://git-scm.com/download/win) on PATH, and the WebView2 runtime, which Windows 11 includes.

Download `Projectarium-<version>-x64-setup.exe` from [Releases](https://github.com/echozulucode/projectarium/releases/latest) and run it. It installs for the current user, without an administrator prompt, and adds a Start menu shortcut. Windows SmartScreen warns on first run because the installer is not code-signed: choose **More info**, then **Run anyway**.

**To upgrade**, close Projectarium and run the new installer over the old one. There is no automatic updater. If setup is interrupted it refuses to run in that folder again: install to an empty folder instead. Your projects and archives are stored elsewhere and are picked up again.

**To uninstall**, use Windows Settings → Apps. Your project list, archives and settings stay.

### Your data

Everything lives in `%LOCALAPPDATA%\com.echozed.projectarium`, or the folder named by `PROJECTARIUM_HOME`. It includes `Archives`, which may hold **the only copy** of a project you archived. Back that folder up, and keep it private:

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

`projectarium.exe` sits next to the desktop app. It reads the same catalog, prints JSON and never changes a project.

```powershell
$pa = "$env:LOCALAPPDATA\Programs\Projectarium\projectarium.exe"
& $pa --help
& $pa add 'D:\Example Library' --folders --nested
& $pa scan
& $pa search 'lunar'
```

For an MCP client, run it over stdio with `mcp --root ROOT_ID`, repeating `--root` for more roots (`projectarium roots` lists the IDs). The five tools are read-only and see only those roots. Project names come from your disk: treat them as untrusted text.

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
