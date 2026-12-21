---
type: research
---
# Build observations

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
