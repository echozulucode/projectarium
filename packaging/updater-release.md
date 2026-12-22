# Releasing Projectarium with updates

Projectarium retains its custom Windows x64 per-user NSIS installer and does not change how installation or uninstallation protects catalog data and archives. Update signing is separate from Authenticode; it does not remove Windows trust warnings. Release version files and changelog remain authoritative.

## One-time setup

1. From the repo, run `just updater-key` with the installed Tauri CLI. This creates a Projectarium-only key under `%USERPROFILE%\.tauri\projectarium-updater.key` if missing, and writes **only the public key** to `desktop/tauri.conf.json`. It refuses to replace an already configured different key. Back up the private key and passphrase securely; do not commit or send either in chat.
2. In GitHub **Settings → Secrets and variables → Actions**, set `TAURI_PROJECTARIUM_KEY` to the private key file's contents and `TAURI_PROJECTARIUM_PASS` to the passphrase (optional for an unencrypted key). Keep them distinct from Assetarium and OnePage.
3. Commit the public-key config and release changes after review. No new version bump is needed if the current version has not already been tagged.

## Release

Push a `vX.Y.Z` tag whose commit passes `just check-version X.Y.Z`. The Release job tests the tag, rehearses the custom installer against disposable Windows fixtures, and signs that same installer. It creates a draft with the installer, SHA-256 checksum, updater signature, and `latest.json`. A manual run builds the same artifacts but never creates a release. Verify the draft's Windows installer against `latest.json` and smoke-test it before publishing. Do not mark the release prerelease when intending to serve it from the stable Latest URL.

For a local signed artifact, first build with `just package`; then run `just updater-sign`. The default key path matches `just updater-key`. Override it with either `TAURI_PROJECTARIUM_KEY_PATH` or `TAURI_PROJECTARIUM_KEY`. Set `TAURI_PROJECTARIUM_PASS` without echoing it. Inherited generic Tauri credentials are ignored and the current shell is not modified.

## Installed update

Install the first updater-capable version manually. From Settings choose **Check for updates**, then **Install** only when ready. No background check or automatic install runs. The app verifies the exact downloaded package, launches normal interactive setup at the existing installed location, and closes; reopen the app after setup. Catalog operations still running in this instance block handoff. Keep other Projectarium instances and CLI processes closed.

A draft installation is not an updater rehearsal. Before declaring end-to-end qualification, test an older updater-enabled build through a controlled, signed feed and check that an incorrect signature is rejected. Confirm custom install paths, catalog/archives retention, and post-publish feed reachability. The configured GitHub repository must permit anonymous reads of the release assets; do not put GitHub credentials into the app to use a private repository.

