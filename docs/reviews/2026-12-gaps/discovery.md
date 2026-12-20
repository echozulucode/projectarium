# Discovery and restart review

Windows debug CLI, disposable local Git only. An external copy of verification/index-bench.mjs used --repos 20 --index --catch-up and 285 loose README projects, two nested repos, one genuine submodule registered from another fixture repo, and a Git repository inside .agents. The expected inventory was 309 including the module. Each generated repo included 60 dependency directories. Timings are single runs with concurrent work, including CLI startup except the first-result counter.

| Baseline | Measured |
| --- | ---: |
| First project counter | 469 ms |
| Full discovery | 2,775 ms |
| Background index | 20,689 ms |
| Restart unchanged | 861 ms |
| Restart with new source file | 972 ms |
| Background index after edit | 5,419 ms |

**Medium, four spurious projects.** CLI search returned 313 rows. The four extra folder projects were .agents/tools, .claude/hooks, tools/.hidden/sub and skills/example/notes with only a README in each. R2.6 and R2.7 exclude the tool or skill itself. The leaf checks at discovery/src/lib.rs:648–650 allow descendants when no outer folder project already suppresses them. The test at discovery/tests/local.rs:412 puts tool descendants under an existing project, masking this case. Carry the exclusion through descendants while still finding Git repositories.

**Passed on this layout.** Search contained 21 regular Git projects, two nested and a correctly parented submodule. The desktop hides the latter by default per ui/main.tsx:1866–1868 and 2100 (source inspection). No additional rows came from Unity Library, PackageCache, venv, conda, node_modules, target, build, docs or README descendants of a folder project. Both restarts avoided root rescans. The first reused all 313 and the second detected only the edited project, consistent with R3.1 and R3.3. This benchmark does not assess live watcher, removals or partial scans.

## Rules 5 recheck

The expanded tool_folders_and_folders_inside_a_folder_project_are_not_projects failed on all four fixture extras before the change. Afterward the 14 discovery local tests passed, including Git repositories within both excluded directory types. The same mixed benchmark with fresh catalog state returned exactly the expected 309 paths (285 folders, 21 regular Git, 2 nested, 1 submodule). No root rescans, zero changed projects on the first restart and one on the second.

| After | Measured |
| --- | ---: |
| First project counter | 344 ms |
| Full discovery | 5,780 ms |
| Background index | 38,673 ms |
| Restart unchanged | 1,224 ms |
| Restart with new source file | 1,645 ms |
| Background index after edit | 7,109 ms |

Total wall times rose under concurrent work. Both scans issued 76 Git calls, with aggregate Git time rising from 17,683 to 37,040 ms. These runs establish the inventory correction and reuse counts. A controlled speed comparison remains open.

With workspace tests and walks finished, the same tree in a fresh catalog returned 309 projects again. The first counter was 265 ms, full scan 1535 ms, background index 15769 ms. Unchanged restart took 663 ms with all 309 reused. After one edit, restart took 838 ms with 308 reused and one changed. Neither rescanned. The subsequent index took 4441 ms. Load differed from the baseline.
