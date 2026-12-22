# Releasing Projectarium with updates

Projectarium ships the normal Tauri Windows x64 NSIS installer in current-user
mode. It includes the desktop app and the CLI used by MCP. WebView2 setup is
intentionally skipped to keep installation offline; WebView2 and Git for
Windows are prerequisites. Small NSIS hooks guard in-place updater targets,
record the installed copy and prevent the uninstaller from deleting catalog
data, including archives that may be the only copy of a project. The previous
handwritten installer is legacy; do not use it for new releases.

## One-time setup

1. Run [the key setup](updater-key.ps1) with *just updater-key*. It keeps
   Projectarium's private key under *%USERPROFILE%\.tauri\projectarium-updater.key*
   and writes only the public key to *desktop/tauri.conf.json*. Back up the
   private key and passphrase securely. Do not rotate the public key for a
   packaging change, or already-installed copies will reject the update.
2. In GitHub **Settings → Secrets and variables → Actions**, set
   *TAURI_PROJECTARIUM_KEY* to the private key file contents and
   *TAURI_PROJECTARIUM_PASS* to its passphrase (omit only for an unencrypted key).
   Do not commit the private key or password.

## Release

1. Run the Windows and portable CI gates on the intended release commit.
2. Run **Actions → Release → Run workflow** to build a signed draft-quality
   installer without creating a release. Locally, *just package* produces the
   unsigned-for-update stock Tauri package and checksum, and
   *just installer-check* exercises the upgrade and uninstall on a clean Windows
   test user. Never run the fixture on top of a real installed copy.
3. Push the version tag only when its commit passes *just check-version X.Y.Z*.
   A tag run tests it, bundles stock Tauri NSIS, rehearses the fixed published
   v0.3.0 installer to the candidate in a custom folder and signs the exact
   candidate installer. The draft includes the installer, SHA-256 checksum,
   updater signature and *latest.json*.
4. Smoke-test the draft installer in a disposable Windows environment. A setup
   launched with */UPDATE* is not proof of signed feed discovery, download or
   rejection of an invalid signature. Rehearse those separately with a controlled
   feed and disposable signing key. Publish as Latest (not prerelease) and
   verify *latest.json* is reachable while signed out.

Update signatures are not Windows Authenticode signatures and do not suppress
SmartScreen. If needed, *just updater-sign* signs a locally built installer for
the update feed, using the application-specific key variables (the default
local key path matches key setup). Do not publish a local test feed.

## Installed update

Use **Settings → Check for updates → Install**. No background check or
automatic install runs. Save your work and close other Projectarium instances
and CLI or MCP processes. Reopen the app after setup. For a manual migration
from v0.3.0, choose the option to keep the existing installation if offered by
setup. If setup cannot migrate it, use Windows Settings to uninstall the old
version, then install the new one; the app catalog, settings and archives are
stored separately and are not removed. Always keep a separate archive backup.
