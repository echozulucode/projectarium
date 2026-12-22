---
type: research
---
# Build observations

## Hosted checks on 21 December 2026

At 23:22 UTC [main 25c4725](https://github.com/echozulucode/projectarium/commit/25c4725e2102c265e98dd35bc6900211c0f2105d) had zero open code-scanning and Dependabot records. [CodeQL 2.27.7](https://github.com/echozulucode/projectarium/actions/runs/50921267934) reported zero results across 27 Rust, 87 JavaScript/TypeScript and 17 Actions rules. [Dependabot](https://github.com/echozulucode/projectarium/security/dependabot) marked glib and the three zip records fixed at 23:02 UTC following 6c1dcbb.

[Portable CI](https://github.com/echozulucode/projectarium/actions/runs/50921267781/job/157190320661) failed lists_searches_previews_and_extracts_dropped_zips at catalog/tests/shelf.rs line 77 comparing sorted archive names. [Windows CI](https://github.com/echozulucode/projectarium/actions/runs/50921267781/job/157190321048) reported invalid Git indexes in secret_files_stay_out_of_the_archive at catalog/tests/archive.rs line 500 and unborn_empty_and_untracked_checkouts_round_trip_without_omissions at line 160. Root causes are unconfirmed.

## 0.3.0 provider comparison, 21 December 2026

[Main at f75984f](https://github.com/echozulucode/projectarium/commit/f75984f2b632ba04c69682becc763355a7780779) had [three completed CodeQL analyses](https://github.com/echozulucode/projectarium/actions/runs/50883269957) with zero results across Rust, JavaScript/TypeScript and Actions. The [separate Catalog run](https://github.com/echozulucode/projectarium/actions/runs/50883086907) failed both jobs. Portable reported the archive-aside watcher test. Windows reported codec and quarantine failures among others. The pending workflow and test changes require their own run.

| Dependabot | Input | Advisory | Minimum fixed | Local candidate |
|---|---|---|---|---|
| 1 medium | Cargo.lock | [glib](https://github.com/advisories/GHSA-wrw7-89jp-8q8g) | 0.20.0 | 0.22.11 |
| 2 critical | catalog/Cargo.toml | [zip](https://github.com/advisories/GHSA-m665-v7pm-7grj) | 9.0.5 | 9.10.0 |
| 3 high | catalog/Cargo.toml | [zip](https://github.com/advisories/GHSA-q7v9-x93c-xqv3) | 9.0.0 | 9.10.0 |
| 4 medium | catalog/Cargo.toml | [zip](https://github.com/advisories/GHSA-8hxf-qr8p-62x4) | 9.0.0 | 9.10.0 |

The three zip records correspond to RUSTSEC-2026-0548, RUSTSEC-2026-0429 and RUSTSEC-2026-0545 respectively. The glib warning is RUSTSEC-2024-0429. The following earlier resolver observation describes the pre-migration lock.

The local offline Cargo resolver paired Tauri 2.11.6 with macros 2.8.0, whose generated menu code referenced a missing error variant. The lockfile selects macros 2.6.3. Recheck on upgrades.
The generated icon helper also needed tauri-codegen 2.6.3. The desktop executable then built and launched.

## Windows cleanup inventory

The disposable NTFS probe queried the volume with FILE_TRAVERSE and used FSCTL_READ_UNPRIVILEGED_USN_JOURNAL. The test machine returned file and parent IDs. A write under a different hard-link name can require matching the file ID itself. The 40k debug fixture took about 200 ms to capture all IDs and 44 ms to check the saved position. Replay and collection limits bound extra work. The availability of this control code and the length of the journal vary across machines.

## 22 December 2026 — Tauri migration fixture

[Release run 50967670503](https://github.com/echozulucode/projectarium/actions/runs/50967670503) passed tests and built the installer; the baseline v0.3.0 setup returned 2. The [pinned Tauri CLI 2.12.5 NSIS source](https://raw.githubusercontent.com/tauri-apps/tauri/tauri-cli-v2.12.5/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi) notes at its reinstall cleanup that an uninstaller launched in place via _?= cannot delete itself. The stock uninstall section attempts to delete that executable. The old Projectarium installer refuses a directory with leftover files unless its entire ownership marker validates. This explains a likely fixture contamination mechanism; no listing was captured on the failed hosted runner, so the exact leftover is not confirmed.

## 22 December 2026 — NSIS bundle binary identity

[Release run 51069800982](https://github.com/echozulucode/projectarium/actions/runs/51069800982) completed both installations and the upgrade, then failed at desktop hash comparison. The [pinned Tauri bundler source](https://raw.githubusercontent.com/tauri-apps/tauri/tauri-cli-v2.12.5/crates/tauri-bundler/src/bundle.rs) specifies the unique UNK-to-NSS marker patch and restores the original compiler output after bundling. Extracted local candidate executable and compiler output were each 19,774,464 bytes; only the three expected marker bytes differed. CLI was identical. No installer execution on the owner account.
