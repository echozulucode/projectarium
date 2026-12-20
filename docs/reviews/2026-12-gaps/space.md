# Reclaim space review, Windows

18 disposable Git repositories, one committed baseline each, output roots ignored. A temporary Rust driver linked against the pa81 debug build called Catalog::add, scan, then cleanup_options separately per project with Artifacts and Squeaky. Times are single wall-clock samples in milliseconds under concurrent review load, excluding scan. No confirmation or deletion. Sizes are apparent MiB, +4 B denotes one hard link to a simulated external store. The pnpm, uv and Next trees also contained external junctions, plus a package junction into .pnpm for pnpm. Payloads use synthetic file lengths and marker names. Only Cargo simulates a multi-GiB output.

Deep includes the Clean column plus the optional, initially selected ignored items shown. A blank offer is written as 0.

| Layout | Clean MiB | Deep extras MiB | Before Clean / Deep ms | After Clean / Deep ms |
| --- | --- | --- | --- | --- |
| npm hidden lock + package | node_modules 2 | 0 | 1545 / 2213 | 2663 / 2362 |
| Yarn classic integrity + package | node_modules 2 | 0 | 1626 / 1948 | 1631 / 1805 |
| Yarn PnP .pnp.cjs + .yarn/cache/demo.zip | 0 | 0 | 1445 / 1505 | 1456 / 1449 |
| pnpm .modules.yaml + .pnpm | node_modules 2 +4 B | 0 | 1431 / 1984 | 1298 / 1622 |
| Cargo CACHEDIR.TAG + debug/deps | target 5121 | 0 | 1819 / 1902 | 1283 / 1610 |
| venv pyvenv.cfg, Scripts, Lib | env 3 | 0 | 1968 / 3013 | 1577 / 1588 |
| conda conda-meta/history + python.exe + Lib | env 3 | 0 | 2287 / 2308 | 1848 / 2373 |
| uv lock + venv | .venv 3 +4 B | 0 | 1631 / 1997 | 3018 / 8790 |
| Next 16 dev + second distDir | .next 2 +4 B, .next-prod 2 | 0 | 2220 / 2451 | 6332 / 11817 |
| Next distDir custom-build, BUILD_ID + build-manifest.json + server | 0 | custom-build 3 | 2181 / 3564 | 10919 / 7097 |
| Vite config + .vite/deps + dist assets | node_modules 1 | dist 2 | 1961 / 2432 | 3345 / 10124 |
| .NET csproj, net8.0 DLL + deps.json, project.assets.json | 0 | bin 2, obj 2 | 1484 / 3384 | 8436 / 8878 |
| Gradle Kotlin DSL, classes + libs | 0 | build 2 | 1372 / 2554 | 2636 / 3673 |
| CMakeLists, CMakeCache.txt + CMakeFiles | 0 | build 2 | 1798 / 3766 | 2954 / 2626 |
| Unity ProjectVersion + manifest | Library/PackageCache 2 | Library/Artifacts/00/demo 1 | 2202 / 3090 | 2710 / 2868 |
| Unreal uproject, object, cache, log | 0 | Intermediate 1, DerivedDataCache 1, Saved 1 | 1574 / 3005 | 3267 / 8132 |
| Godot project.godot, .gdignore, imported texture, uid_cache.bin | 0 | .godot 3 | 1416 / 1895 | 3905 / 4161 |
| Flutter pubspec, package config, flutter_build, APK | 0 | .dart_tool 2, build 1 | 1232 / 2563 | 2395 / 3720 |

## Findings

- High. Clean silently misses arbitrary Next distDir names even with both output markers. The name restriction in preview/src/walk.rs:57–64 covers .next variants only. Keep arbitrary source directories safe, never execute config.
- High. .NET, Gradle, CMake, Unreal, Godot and Flutter receive no recognized output. Vite dist and Unity Artifacts also lack recognition. See preview/src/walk.rs:225–233, 412–431. Require ecosystem and output markers before promoting any. Saved may contain user saves and should stay outside automatic recommendations. Unity Deep warns Library cannot be cleaned whole, but does offer the extra artifact individually.
- Medium. Yarn PnP's 1 MiB ignored cache is excluded from both with “Protected location” at .yarn (preview/src/walk.rs:263). Keep tracked offline packages and configuration protected.
- Informational. A repository literally named venv was unavailable after scan under R2.9. The venv measurement used a neutral project name. The initial .NET fixture without deps.json also missed both folders (2276 / 2947 ms).

## Integrated build

The table’s size columns show the original offers. In the integrated Windows debug build three outputs moved from ignored Deep clean extras to recommended whole folders in both modes. The custom Next build added 3 MiB to Clean, CMake added 2 MiB, and Godot added 3 MiB. The remaining offers and exclusions were unchanged. These represent separate synthetic projects. The measured sizes do not predict physical disk space recovered.

The second pass used neutral project names, the .NET fixture with deps.json, and the same output layouts. Timings include competing workspace checks. A spot check during the custom Next measurement found 24 Git processes. These wall times do not isolate classifier performance.

Real Git test `marked_builds_are_whole_units_but_lookalikes_survive` initially returned zero entries instead of three. Both modes now offer all three with correct sizes. The test also confirms deletion in the disposable fixture and checks that lookalikes, including in-source CMake and a source tree with Next markers, survive. R4.9–11 limit recognition to known top-level layouts. Custom names outside the listed patterns, additional executable files and Visual Studio solution layouts stay out. Godot's recognized cache may include editor state.

## Large dependency tree

A separate Windows debug driver extended the pnpm junction fixture in catalog/tests/cleanup_flow.rs with 400 directories of 100 ordinary 4096-byte files each. It also kept the 50 shared hard links, external junction, secondary Next output and ignored notes lookalike. Both builds offered 163,844,170 bytes for Clean and 163,844,174 for Deep clean. Confirming just the two recommended units reported 163,844,128 bytes reclaimed (156.25 MiB rounded) on both builds. External files and the notes survived. This is the receipt's allocation estimate, not a volume free-space delta.

| Operation | Before | After |
| --- | ---: | ---: |
| Clean review | 23.39 s | 16.95 s |
| Deep clean review | 26.95 s | 23.76 s |
| Clean confirmation | 144.12 s | 72.94 s |

Single samples under different concurrent workloads. The fixture verifies coverage at scale. It does not establish a speedup.

After the workspace tests and walks finished, a repeat of the three changed fixtures measured Clean / Deep clean at 1054 / 1161 ms for custom Next, 959 / 1154 ms for CMake and 1001 / 1164 ms for Godot. All three had the same offers as the integrated run.

## PA-8.6 compiler fixtures · Windows

The same three one-MiB-per-file fixtures were run with the new classifiers. Each row is a separate real Git project. Measured under concurrent load with the debug build. The earlier runs above recorded zero Clean bytes for all three. These are offered sizes.

| Layout | Clean | Additional Deep clean | Clean / Deep ms |
| --- | --- | --- | --- |
| .NET | bin 2 MiB and obj 2 MiB | none | 3390 / 1577 |
| Gradle | build 2 MiB | none | 1426 / 3196 |
| Flutter | .dart_tool 2 MiB | build 1 MiB via local ignore | 1418 / 4291 |

The small mixed fixture in catalog/tests/generated_units.rs tests confirmation, mixed source files, absent and mismatched project markers, an outside junction and configuration drift. The --actions walk selects four compiler units and Cargo target, verifies all five are removed by one confirmation, and retains the C# source. These synthetic layouts are intentionally narrow. Extra runtime content, native libraries, additional Gradle output subfolders or other Flutter tooling may prevent recognition. Nothing executes a build or restores a dependency.
