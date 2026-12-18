---
type: research
---
# Build observations

The local offline Cargo resolver paired Tauri 2.11.6 with macros 2.8.0, whose generated menu code referenced a missing error variant. The lockfile selects macros 2.6.3. Recheck on upgrades.
The generated icon helper also needed tauri-codegen 2.6.3. The desktop executable then built and launched.
