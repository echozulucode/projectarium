# Changelog

## 0.4.0

Faster, more responsive cleanup and update notifications.

- Clean recognized disposable folders much faster using pinned file handles and parallel subtrees, including read-only package files. Protected files and unsupported streams remain blocked.
- Confirm a cleanup and return to the catalog immediately. The background queue shows progress, reclaimed space, and receipts, and runs one cleanup at a time.
- Prioritize interactive review and cleanup over background checks. Reuse concurrent project listings and parallelize large tree summaries.
- Check for updates quietly after startup. The update notice includes release notes and download progress; confirmed cleanups finish before setup begins.
- Retain the standard Windows current-user installer, existing catalog and archives.

## 0.3.2

Archive ZIPs named for long-term storage.

- Archive ZIPs are now named by date and project, for example `20261222-projectarium.zip`, so a ZIP moved to other storage still says what it holds. A second archive of the same project on the same day gets `-2`.
- Archives made by earlier versions are renamed once when the app starts, dated the day each was archived. Their contents are unchanged and they still verify and restore.

## 0.3.1

Windows packaging and documentation improvements.

- Switched Windows packaging to the standard Tauri NSIS installer.
- Clarified installation, updates, and where to get help.
- Added screenshots showing the project catalog, cleanup review, and archive browser.

## 0.3.0

First public release.

- **Clean** and **Deep clean** in one review with both totals side by side, for one project or many. No typed codes.
- **Archive** a finished project: clean, ZIP, verify, then delete the folder. Anything that cannot be stored is left out and listed instead of failing the archive.
- **Archive section**: search file names across all archived ZIPs, browse, preview text and save a single file.
- Find older projects, the projects with the most space to reclaim, and duplicate checkouts of one Git origin.
- The project list appears in seconds and restarts reuse saved results.
- A read-only command line and MCP server.
- Windows installer for the current user with a Start menu shortcut and an Installed apps entry. Uninstalling keeps your archives.
