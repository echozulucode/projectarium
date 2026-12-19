# 04: Safety and friction matrix

## The core distinction

The current engine treats three different kinds of evidence as one gate. Separating them removes most of the friction without weakening any real protection.

| Kind of evidence | What it proves | What it is needed for | Depends on Git? |
|---|---|---|---|
| **Generated** | The content is regenerable output of a package manager or build tool. Examples: Cargo fingerprints and layout, the npm lock graph and installed manifests, the Python `pyvenv.cfg` and RECORD hashes. The inputs (manifest, lockfile) stay behind. | Deleting build output and dependencies | **No.** If Git exists, tracked or staged paths inside the folder stay immune. |
| **Recoverable** | A way back exists: a verified ZIP whose digests match the live source, a surviving copy whose history contains everything, or the Recycle Bin. | Removing anything that is not regenerable | Only for duplicate containment |
| **Git fidelity** | A Git copy is a faithful stand-in for another. This covers fsck, config, hooks, attribute filters and reachability. | Using one checkout as proof that another is redundant | Yes, but only for that purpose |

**When a condition informs, warns or blocks:**

- **Informational.** It describes the project but does not change what can safely happen to the selected items. Examples: no remote, no first commit, dirty source tree, merge in progress (for generated output), no `.gitignore` rule.
- **Warning.** The user should see it before confirming, but it does not make the selected action unsafe. Examples: unsaved work in a project being archived, a large folder that won't fit in the Recycle Bin, a ZIP that includes `.env`.
- **Block.** Proceeding could destroy something that is neither regenerable nor recoverable. Examples: tracked or staged files inside an output folder, unknown members in a folder offered as generated, unique commits or changes in a copy being removed, links or junctions escaping the project, a protect marker, the item changing between review and apply.

---

## Operation matrix

The **Confirmation** column uses these tiers:

| Tier | Confirmation |
|---|---|
| T0 | None. Undo is offered instead. |
| T1 | A single confirm whose button names the action and size |
| T2 | A single confirm with the exceptions highlighted |
| T3 | Type the project name |

| Operation | Actual risk | Required evidence | Default behaviour | Confirmation | Recovery |
|---|---|---|---|---|---|
| Clean verified build output, committed Git repo | Lose hand edits made inside `node_modules` or `target`. Lose tracked files that live inside an output folder. | Manager verification of every member; regeneration inputs present outside the folder; no links out; nothing tracked or staged (index ∪ HEAD); no protect marker; revalidated at apply | Preselected | **T1**: "Clean 4.27 GB" | Rebuild or reinstall. Nothing retained. |
| Same, repo with no first commit | Same, plus staged blobs | Same, using the index as the tracked set. No fsck wording checks. | Preselected | T1 | Same |
| Same, dirty repo (uncommitted source changes) | Same. Dirty source does not touch generated folders. | Same. Dirty state is shown as information. | Preselected | T1 | Same |
| Same, non-Git folder project | Same. No tracked set exists. | Manager verification and regeneration inputs only | Preselected when verified | T1 | Same |
| Same, project on a different drive from the catalog | Same | Same. **No same-volume rule** (that rule only exists for quarantine). | Preselected | T1 | Same |
| Clean ignored files ("Other ignored files") | Ignored does not mean disposable: logs may matter, scratch may be work | Ignored by the project's own rules (personal and global excludes don't qualify); not tracked; not a nested repo; not private-looking | Listed, **never preselected** | T1. The summary line names them: "includes 2 ignored files → Recycle Bin". | **Recycle Bin.** If an item can't be recycled: an explicit per-item "Delete permanently or skip". |
| Private-looking ignored files (`.env*`, keys, certificates, `*.db`, `*.sqlite`, `*.tfstate`, IDE settings, `local.settings.json`) | Credentials and unique local data | — | **Never offered.** Listed under *Kept*. | — | — |
| Batch cleanup (N projects) | Same as single, multiplied | Per-item revalidation; internal chunking | Ready items preselected; projects that can't be cleaned listed with a reason | **T1** once for the whole batch. Unselected exceptions never escalate. | Same as single. Independent failures don't stop the batch. |
| Archive | None to the source. Disk space used by the ZIP. | Digest round trip of every retained file. Git refs recorded as a fidelity label, not as blockers. | Leave out verified regenerable output; keep the original | T1: "Archive" | The source is untouched |
| Archive and remove the original | The ZIP becomes the only copy | Verified ZIP extraction; digest match against the live source immediately before removal; no protect marker | Offered as an unchecked option | **T2**, stating "The ZIP will be the only copy". **T3** if the folder can't go to the Recycle Bin. | Restore from the ZIP; the Recycle Bin while it holds the folder |
| Remove a duplicate checkout | Unique commits, branches, tags, stashes or working-tree changes | Every local object, branch tip and tag reachable from the kept copy; no stash; index and working tree equal HEAD apart from verified generated output; no protect marker. **No ZIP required.** | Suggested, not preselected, inside the duplicate group | **T1** for proven-redundant copies, naming the kept copy | Recycle Bin, or re-clone from the kept copy. Optional ZIP. |
| Remove a copy with unique work | Loss of that unique work | — | **Blocked**, with an explanation and **Archive and remove** offered | — | — |
| Delete an unwanted project (no other copy, no archive) | Irreversible loss of unique work | Nothing makes this safe | Offered as **Move to Recycle Bin** only | **T2**, naming unsaved work. **T3** (type the name) if it can't be recycled. | Recycle Bin |
| Restore an archive | Overwriting newer work | Destination vacant; ZIP digest check | Original location if vacant, otherwise a sibling folder | **T0**, because it is additive | Delete the restored copy |
| Hide or forget a project from the catalog | None: catalog only | — | — | **T0**, with an Undo toast | Undo, or unhide from the root |
| Protect a project (keep marker or in-app flag) | None: it is a veto | Marker present, or a flag stored in the catalog | Honoured by every operation | T0 | Unprotect |
| Release legacy quarantine | Data the user may believe is kept | Receipt and identity check | Listed in Activity | **T1** (to the Recycle Bin), T3 if permanent | Recycle Bin |
| Restore legacy quarantine | Overwriting | The original location is vacant and the parent identity matches | Restore to the original location | T1 | — |

---

## Quarantine, Recycle Bin, permanent deletion and verified archive

| | App quarantine (today) | Windows Recycle Bin | Permanent deletion | Verified archive (ZIP) |
|---|---|---|---|---|
| Space recovered | **None** (same-volume move) | None until emptied, then all of it | Immediate | Negative while the original exists; positive once it is removed (compressed) |
| User understanding | Low. A private folder; no in-app restore or purge for files. | High. A universal Windows concept. | High | High |
| Recovery | Manual for files; in-app for checkouts | Restore from Explorer, or an in-app Restore that calls the shell | Rebuild only | Restore to a folder |
| Lifetime | Forever. Grows on the system drive. | Bounded by quota; Storage Sense or the user empties it | — | Until the user deletes it |
| Limits | NTFS; same volume as the catalog | Per-volume quota (items over it are deleted after a prompt); unavailable on some network, removable and FAT volumes; slow for 100k-file trees | — | Needs space for the ZIP plus a test extraction |
| Concurrency safety | Handle-bound and identity-checked | `IFileOperation` is **path-based**: there is a window between the check and the recycle | Handle-bound (exists today) | Read-only |
| Implementation complexity | High: journals, `origin.key` HMAC, recovery flows, installer continuity | Low to medium: COM `IFileOperation` with `FOFX_RECYCLEONDELETE`, a pre-flight quota check and post-verification | Built | Built |
| User obligations | Back up `origin.key` and receipts; manage storage manually | None | None | Keep the ZIP somewhere safe |

### Recommended model

1. **Verified generated output: permanent deletion only.** Recycling `node_modules` is slow, keeps the space and protects nothing that a reinstall can't restore. Remove "Move to quarantine instead".
2. **Ignored files the user opted in: Recycle Bin.**
3. **Whole projects and duplicate copies: Recycle Bin,** after either containment proof (duplicates) or a verified ZIP (archive and remove). The archive is the long-term way back; the Recycle Bin is the short-term undo.
4. **When the Recycle Bin can't take an item** (over quota, unsupported volume), never fall back silently. Ask explicitly with T3 for unique content, or T1 for an already-archived or proven-redundant copy, stating where the other copy is.
5. **Application-managed quarantine is retired for new operations** and kept as a legacy recovery view.

### Required engineering safeguards for the Recycle Bin [needs authorization]

- **Close the path-based race.** Before recycling, rename the item by handle, with identity checks, to a unique staging name in the same parent, and recycle that path. Verify afterwards that the item left the source.
- **Pre-flight checks.** Check the volume supports recycling (`SHQueryRecycleBin`) and estimate the size against the bin's quota. Refuse rather than let Windows delete permanently. Never pass `FOF_NOCONFIRMATION` in a way that turns an oversized recycle into a silent delete.
- **Keep the protect marker**, the no-follow rule for links and junctions, and apply-time revalidation exactly as today.
- **Add fixture tests** for: oversized item, non-NTFS volume, item changed after review, locked file mid-recycle, a junction inside the tree, and a 100k-file tree.

### Existing quarantine data and recovery commitments

These must remain supported:

- Keep reading `quarantine-<id>/receipt.jsonl`, `cleanup-<id>/receipt.jsonl` and signed `checkout-<id>/receipt.json`.
- Keep `origin.key` and HMAC verification for as long as any legacy checkout receipt exists. Never rotate or delete the key while one does. It becomes an internal detail with no user-facing instructions.
- Keep checkout recovery to the original vacant folder (`recover_checkout`) unchanged.
- Add per-operation **Restore** for legacy *file* quarantine. It goes to the original vacant location, with handle and identity checks matching the README's manual guidance. Today there is no in-app restore.
- Add **Release** for legacy quarantine. It goes to the Recycle Bin, or is deleted permanently with T3 when it can't be recycled. *Needs authorization*: it is irreversible for data the user may assume is kept.
- The installer and upgrade gates (PA-5.2 and PA-5.3) keep carrying legacy directories. Add a fixture for "legacy quarantine present, new model active".
- New operations write a v2 receipt (`disposition: deleted | recycled | archived_then_recycled`) to the same Activity history.

---

## Git requirements, operation by operation

| Operation | Git evidence that matters | Not needed (today's restriction → proposed) |
|---|---|---|
| Clean verified build output | If Git exists, tracked and staged paths inside the folder stay immune. Nothing else. | First commit · remote · clean tree · root ignore rule (→ informational) · tracked `Cargo.toml`/`package.json` (→ the file exists locally) · fsck wording for unborn repos (→ remove) · merge or rebase in progress (→ warning) · same volume as the catalog (→ remove) |
| Clean ignored files | Ignore attribution from the repository's own rules; not tracked; not a nested repo | First commit (→ remove; the index protects tracked paths) · four-filename allowlist (→ category rules plus a private-file denylist) |
| Clean in a non-Git folder | None | "Independent Git checkout" requirement (→ manager verification only) |
| Archive | None to *copy* the files. Record HEAD, refs and fsck as a restore-fidelity label. | Config allowlist, installed hooks, historical attribute filters as blockers (→ label "Git history may not restore exactly") |
| Archive and remove | None beyond the ZIP's digest match against the live source | Any Git state. The ZIP covers everything, Git or not. |
| Remove a duplicate | Every local commit, branch tip and tag reachable from the kept copy; no stash; index and working tree equal HEAD (excluding verified output) | Identical HEAD (→ reachability) · byte-identical `COMMIT_EDITMSG`, `description`, hook samples (→ ignore) · multiple remotes (→ warning) · mandatory ZIP (→ optional) · same volume (→ remove) · hard-linked objects (→ verify content, explain plainly) |

**Answers to the specific cases.** A prototype without a first commit, an abandoned experiment, a repository without a remote, a dirty working tree, an entirely local project, a project never under Git, and a project the owner intentionally never committed can **all** have verified build output and dependencies cleaned. None of these conditions changes whether `target`, `node_modules` or `.venv` is generated.

History evidence only matters when the question is "is this the only copy of unique work?". That question arises only for Remove. For Archive and remove, the verified ZIP answers it without Git.

---

## Current restrictions, classified

| # | Restriction | Evidence | Verdict |
|---|---|---|---|
| R1 | Squeaky Clean blocked before the first commit | `evidence.rs:179-185` | **Remove.** The index already protects tracked paths. |
| R2 | Cleanup requires an independent Git checkout | `evidence.rs:169-171`, `actions.rs:175-177` | **Relax** for manager-verified folders |
| R3 | Every cleanup, including deletion, must be on the catalog's volume | `actions.rs:184-186` | **Remove** for deletion. This is a quarantine artefact. |
| R4 | A whole folder needs a root `.gitignore` rule; a global exclude blocks it | `actions.rs:248-252` | **Informational** |
| R5 | The manifest must be tracked | `policy.rs:496-503` | **Relax** to "exists, regular, local" |
| R6 | Merge, rebase or sparse checkout blocks cleanup | `policy.rs:451-469` | **Warning** for generated output; keep blocking Remove |
| R7 | Unborn-repo check depends on exact fsck wording | `policy.rs:270-394` | **Remove** for cleanup |
| R8 | 32,768 members, 4 GiB, 24 levels per tree; Cargo binaries over 128 MiB | `trees.rs:119-205`, `cargo.rs:6` | **Relax** (engineering bound). Use streaming verification and realistic fixtures. Keep "unknown member → protected". |
| R9 | Dot-files outside an allowlist, non-ASCII names, `~` reject the whole tree | `trees.rs:161-180` | **Relax.** Keep the secrets-name vetoes. |
| R10 | 128 items per operation | `actions.rs:13` | **Remove from the UI.** Chunk internally. |
| R11 | 32 projects per review | `evidence.rs:10` | **Remove from the UI.** Chunk internally. |
| R12 | Five-minute review expiry | `actions.rs:303`, `archive.rs:266`, `removal.rs:238` | **Hide.** Invalidate on change, refresh or session end; rebuild silently. |
| R13 | Typed codes and phrases | `actions.rs:593-597`, `removal.rs:237` | **Remove**, except T3 (type the project name) |
| R14 | Stop at the first failure | `actions.rs:721-728` | **Relax.** Continue past independent item failures; stop on systemic ones. |
| R15 | One attempt per review; one pending draft | `actions.rs:34, 512, 536` | **Relax.** Retry failed items with fresh revalidation. |
| R16 | Whole-checkout evidence compared byte for byte at apply | `actions.rs:477-483` | **Scope** to the selected entries, the tracked set and protection |
| R17 | Squeaky Clean limited to four filenames | `policy.rs:197-201` | **Replace** with category rules |
| R18 | A duplicate candidate must have no untracked or ignored paths | `redundancy.rs:153-154` | **Relax.** Verified output goes with it; unique files block, with choices. |
| R19 | Identical HEAD and branch tips | `redundancy.rs:335-356` | **Relax** to reachability |
| R20 | Byte-identical passive Git metadata | `redundancy.rs:240-246`, `373-374` | **Remove** |
| R21 | Stash present; multiple remotes | `redundancy.rs:44-50`, `286-287` | **Keep** the stash block; multiple remotes becomes a warning |
| R22 | Full ZIP required before removal | `removal.rs:193-197` | **Optional** |
| R23 | Removal goes to quarantine on the catalog volume | `removal.rs:182-184` | **Replace** with the Recycle Bin |
| R24 | Archive refuses common Git configs, hooks and filters | `source.rs:72`, `116-124`, `212-303` | **Relax** to a fidelity label |
| R25 | Archives and restores only in `%LOCALAPPDATA%` | PA-4.1 | **Relax** with a Rust-owned picker and root-overlap checks |
| R26 | `.projectarium-keep` veto | `actions.rs:16-27` | **Keep.** Add an in-app Protect flag so users don't have to write into the project. |
| R27 | Tracked and staged immunity; link and junction no-follow; protected Windows locations; sync placeholders | `preview/src/lib.rs:206-219`, `walk.rs`, `locations.rs` | **Keep** |
| R28 | Apply-time revalidation, handle-bound deletion, receipts | `actions.rs:683-919` | **Keep.** Receipts become optional reading. |

## Recommendations that need additional authorization or engineering safeguards

| Item | Why |
|---|---|
| Recycle Bin disposal for files and whole projects | A new path with an irreversible fallback. Needs the safeguards above. |
| Archive and remove; delete project | Reverses plan §4.3: "a complete, verified archive is not permission to remove the original". Permanent project deletion is currently disabled by policy. |
| Cleanup for non-Git folder projects | A documented exclusion today (PA-6.3) |
| Duplicate containment proof (R18–R22) and an optional ZIP | Needs new real-Git fixtures: a candidate behind the kept copy, differing `COMMIT_EDITMSG`, generated output inside the candidate, stashes, unpushed tags, hard-linked objects |
| Ignored-file category rules and the private-file denylist | Needs a curated, tested pattern set |
| Relaxing tree limits (R8, R9) | Streaming verification; realistic npm, Cargo and Python fixtures at 100k+ files and 10+ GiB |
| Archive destination outside catalog storage | Rust-owned picker, root-overlap and protected-location checks, receipt lookup by ID |
| Legacy quarantine release | Irreversible for data users may assume is kept |
| Removing typed codes and expiry, and one confirmation per batch | No new capability, but changes the documented gates in contract PA-3.1, 5.1, 6.7 and 7.3 |
| Amending AGENTS.md ("separate actions with separate review") and plan §4 | A product-level decision for the owner |
