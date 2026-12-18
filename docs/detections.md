---
type: requirements
---
# PA-4.2 rules and detections

## What to look for

| Observation | Rule | What to do |
| --- | --- | --- |
| Related checkouts | Group at least two known origins by a catalog-keyed fingerprint. Normalize supported host and transport syntax, preserve repository path case and discard credentials, query and fragment. Ambiguity stays unknown. | Compare every path and checkout ID. Matching origins can contain different work. |
| Possible changes | Show staged, possible unstaged and untracked evidence. A metadata difference can come from copying. | Inspect the changed checkout before considering any action. |
| No remote | Distinguish no configured remote, another remote without origin, a local destination and unreadable configuration. | Check for another copy. A remote name alone proves nothing about backup. |
| Possible local-only history | Count stashes, branches missing upstreams and commits outside locally known remote refs, including detached HEAD. No fetch. | Check branches and saved work. Tracking refs can be stale. |
| Old or quiet projects | Compare observed file writes and local commit dates separately. Default window is six calendar months. Show uncertainty and coverage alongside the activity rating. | Filter for quiet projects and review older evidence first. A timestamp cannot identify a human edit. |
| Incomplete observations | Keep canceled or offline results stale. Exclude stale projects from fresh checks. Failed checks stay unchecked. | Refresh the root or resume checks before comparing coverage. |
| Project type | Separate ordinary repositories, nested checkouts, submodules, linked worktrees, bare repositories and opt-in README projects. Exclude ignored reference clones. | Keep checkout identities separate even when paths overlap. |

## Boundaries

- On Windows reject broad profile and volume roots, OS and installation trees, managed data, other profiles, AppData, temporary and credential stores, catalog storage, build, dependency and package-store descendants. Apply exclusions even to explicitly selected descendants and old index rows. A workspace named Windows elsewhere can qualify.
- Reject ambiguous aliases and unsupported volumes. Skip junctions, links and offline or recall-on-access entries. Recognized sync folders are inventory-only. Unregistered providers may be indistinguishable from ordinary storage.
- Selecting a notice narrows results. It never selects files for a move. **Review cleanup** opens build output with **Squeaky Clean** available separately. Show protected and uncertain entries. Require explicit file review, confirmation and revalidation before deletion or quarantine. A present or unreadable `.projectarium-keep` vetoes cleanup in its scope.
- **Review ZIP archive** identifies source, destination and optional omissions. Include by default, require explicit creation and verify the ZIP. Restore separately into a new location. Neither action cleans the source.
- No observation authorizes deletion. No automated approvals. Only verified generated output is eligible for permanent deletion through ordinary cleanup. Squeaky Clean and checkout removal use quarantine. A same-origin suggestion can open a separate desktop review. Only a clean independent survivor with matching history plus a current full ZIP and explicit confirmation can qualify for reversible checkout quarantine.

## Future detection targets

Consider additional manifests, extracted snapshots, partial and shallow clones, LFS dependencies, estimates of recoverable space and drift since archive verification. Test each against generated folders, shared stores and monorepo children before enabling it.

## Observation priority

The default order puts possible edits and related checkouts with changes first. Local work signals follow, then missing or uncertain backup destinations, other same-origin groups and quiet activity. Within each priority, larger groups appear first. The alternative sort uses the affected project count first. Counts overlap. A large group and a high priority both invite review and confer no authority to move files. Each observation covers only fresh checked results matching the current search and root. Failed checks stay unchecked.

## Older projects

The latest known qualifying write or reachable local commit must be strictly earlier than the cutoff, by default six UTC calendar months ago. Require zero recent paths and dated Dormant or Review evidence. A checked repository before its first commit with no source or commit dates may use a limited folder timestamp. Exclude unknown history, incomplete path coverage, stale results and missing dates. Never infer a human edit or permission from age.

## Duplicate comparison

The sidebar counts current, distinct checkouts with at least one other matching origin in the search, license and root scope. Group membership requires a current observation with a matching checkout ID and a supported origin fingerprint. Missing, local path, ambiguous or unknown remotes cannot produce these groups. Older only filters members after grouping, which can leave one visible copy. It does not hide the original group count. A matching origin implies neither identical contents nor a verified backup.

A confirmed keeper is a private per-origin preference. Selecting a group skips it. Check the saved ID again at removal review and execution, even if the origin or visible group has changed.

## Standalone folder discovery

Opt in per root. Outside Git, accept a regular README.md at any scanned depth. Also check the root and its immediate children for pyproject.toml, Cargo.toml, package.json, go.mod, paired .project and .classpath, requirements.txt with a Python script, or at least two Python scripts with a Markdown file. These are direct, regular files. Generated trees and linked markers do not qualify. A date prefix, archive, image, spreadsheet or single script alone is insufficient.

## Individual folder inclusion

**Add project** selects a single non-Git directory without requiring a marker. Preserve its physical identity across refreshes. Reject protected or generated locations, links, Git directories, Git descendants and catalog storage. An unavailable or replaced folder cannot authorize an archive. Selecting a parent as a scan root remains independent.

Activity considers modification times of regular files, including artwork and documents, under the same path limits and generated-tree exclusions. This reads metadata only. It cannot establish human activity. A nested Git boundary makes coverage incomplete and blocks full archival. Neither the inventory nor a selection enables file quarantine or checkout removal.

## Dependency folder cleanup

Only the exact top-level names `target`, `node_modules`, `venv` and `.venv` enter the manager-specific folder policy. A local ignore rule, a supported manager layout, current Git checks and a complete local inventory are required. Refuse protected or unaccounted-for members, tracked and staged paths, shared storage, external links, extra streams and overlapping registered roots. Whole-folder choices do not authorize ZIP omissions.

- Cargo checks the local manifest and debug or release layout. Windows x64 MSVC workspace builds with an explicit target triple can qualify, including matched static and dynamic library outputs and hard-linked linker files. Supported outputs include fingerprints, diagnostics, dependency records, binaries, incremental caches, interrupted builds, checks, tests, benches and examples. An empty target/tmp requires test or benchmark evidence. Test executable aliases must match verified build outputs. An absent build lock needs a verified cache tag, crate fingerprint evidence and dependency records. Hard links require every name inside the same target. Unknown build-script output, custom profiles and individual binaries over 128 MiB can block the folder. Independently verified Cargo metadata can still be offered separately for a mixed tree.
- npm requires a local package.json, no workspace or cache override and matching package names and versions. Prefer the installed v3 lock. Only when it is absent, accept a supported project v2 lock with matching legacy and package maps, recorded integrity metadata, installed manifests and a reachable dependency graph. Pin the project manifest and lock digests to the reviewed tree. This is an offline consistency check. No package tarballs are fetched or verified. CommonJS directory and extensionless entry points must resolve unambiguously. Check scoped and nested packages, exact declared modules, types, exports, paired source maps, documentation and supported Windows command shims. Also check dual module layouts, browser remaps, local imports, exact typesVersions paths and matching prerelease versions. Globs alone cannot authorize extra files. Linked packages stay protected.
- Windows Python requires a local Python 3 environment with system packages disabled. Check launchers, activation scripts, the generated Python 3.13 ignore file, pip metadata and supported source-matched timestamp caches. Installed modules require supported RECORD entries with matching sizes and SHA-256, SHA-384 or SHA-512 digests. Verify recorded bytecode hashes and source headers. Support compatible stable-ABI Windows extensions and bounded prerelease, development and post-release versions. Supported wheels can include type stubs, declared console scripts, optimized caches and CPython extensions with matching ABI, platform tag, PE architecture and digest. Unrecorded extras, editable layouts and unsupported scripts stay put.
- Inspection is bounded to 32,768 members, 24 levels and 4 GiB per tree, subject to the existing project inspection limits. Local manager evidence cannot establish that a dependency was never edited. Stop writers before cleanup. A complete hash and listing check at the move narrows the remaining race with concurrent writes.

Squeaky Clean groups locally ignored folders. A scratch folder qualifies only if each member independently qualifies under the existing scratch rules and the full tree matches at confirmation. Unknown files block the whole group. The approved names are `scratch.tmp`, `generated.tmp`, `compiler.log` and `build.log`.

Before the first local commit, ordinary cleanup and full archive can proceed on a verified initial branch. Allow regular staged files only when all stored objects are accounted for by the index. Reject missing blobs, unrelated objects, conflicts and ambiguous history. A staged path always remains protected against cleanup. Squeaky Clean still requires a saved baseline.

## Cleanup recommendations

Rust marks only eligible generated artifacts as recommended. Ignored scratch output stays unchecked, and unknown members remain protected. The desktop opens ordinary output directly. It offers a single confirmation only for a nonempty artifact draft without blockers, warnings or exclusions. Both paths require exact draft IDs, one-use selection, fresh evidence and a receipt. Switching modes starts a new review. No other actions inherit the defaults.
