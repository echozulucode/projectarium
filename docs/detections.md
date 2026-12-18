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
- Selecting a notice narrows results. It never selects files for a move. **Review cleanup** offers **Build artifacts** or **Squeaky Clean**. Show protected and uncertain entries. Require explicit file review, confirmation and revalidation before quarantine. A present or unreadable `.projectarium-keep` vetoes moves in its scope.
- **Review ZIP archive** identifies source, destination and optional omissions. Include by default, require explicit creation and verify the ZIP. Restore separately into a new location. Neither action cleans the source.
- No observation authorizes deletion. No automated approvals. Permanent deletion stays disabled. A same-origin suggestion can open a separate desktop review. Only a clean independent survivor with matching history plus a current full ZIP and explicit confirmation can qualify for reversible checkout quarantine.

## Future detection targets

Consider manifest-only projects, extracted snapshots, partial and shallow clones, LFS dependencies, estimates of recoverable space and drift since archive verification. Test each against generated folders, shared stores and monorepo children before enabling it.

## Observation priority

The default order puts possible edits and related checkouts with changes first. Local work signals follow, then missing or uncertain backup destinations, other same-origin groups and quiet activity. Within each priority, larger groups appear first. The alternative sort uses the affected project count first. Counts overlap. A large group and a high priority both invite review and confer no authority to move files. Each observation covers only fresh checked results matching the current search and root. Failed checks stay unchecked.

## Older projects

The shortcut requires a dated dormant result, with no recent qualifying writes or local commits. A low-activity project can have recent work and therefore appears only in the broader quiet filter. Unchecked, stale, undated and incomplete results cannot satisfy the older-project shortcut. The inactivity threshold defaults to six calendar months. All projects remain discoverable at any setting.
