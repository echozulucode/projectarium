# Safety review · Windows, 2026-12-19

## Critical · Private files disappear inside whole folders

A disposable real Git repository used the npm fixture from catalog/tests/cleanup_flow.rs with an added synthetic node_modules/demo/.env.local and an ignored app/sub/pa_review.tmp. Catalog::cleanup_options(Squeaky) and confirm_cleanup with every entry selected returned deleted for node_modules and recycled for the scratch file (simulated bin). The .env.local file no longer existed. Both cleanup modes use catalog/src/trees.rs:25–87 through catalog/src/actions.rs:270–294. This walk checks protected locations, .git and keep markers but skips the private filename policy in preview/src/lib.rs:81. Preserve the entire unit if it contains local secrets or databases. Avoid treating ordinary package metadata such as a shipped .gitignore as a secret.

## High · Windows rejects mixed separators in Deep clean

catalog/src/actions.rs:485 joins a slash-delimited relative path to the checkout. The nested scratch receipt above kept app/sub/pa_review.tmp. catalog/src/recycle.rs:189,207 passes the original UTF-16 directly to SHCreateItemFromParsingName. A read-only call on a disposable nested file with spaces returned S_OK for backslashes and 0x80070057 (invalid argument) for one or two forward slashes. A verbatim drive prefix also failed. The simulated bin succeeded, hiding this defect. Test actual shell parsing with a nested path. No real bin operation was performed.

## High · Review and deletion are separate filesystem walks

catalog/src/trees.rs:560–621 revalidates directory identity and a path/size/time fingerprint, drops preflight handles, then lists members again during removal. An unreviewed addition can be deleted and swapping a directory for a junction between metadata and recursion can redirect the walk. The caller pins the checkout and top unit but not each intermediate directory before descending. This is a code finding, not a reproduced race. Pin ancestors and bind deletion to reviewed membership. Metadata does not detect same-size edits with restored timestamps. Shell recycling remains path-based after validation (catalog/src/recycle.rs:3–7).

## Controls observed

Windows real-Git cleanup_flow tests passed individually in the suite for pnpm_packages_and_a_second_next_build_are_cleaned_without_touching_link_targets (outside junction and hard links), unselected_warnings_do_not_change_how_clean_is_confirmed (force-added node_modules file), a_review_left_open_is_rebuilt_silently_unless_a_selected_item_changed (rewritten output survives), and deep_clean_keeps_tracked_files_and_private_names_inside_ignored_folders. catalog/src/quarantine.rs:176–197 opens the reparse point itself and checks the tag and offline/recall flags. catalog/src/trees.rs:46–51,68–74 rejects nested .git and unsupported reparse points. No live sync provider, concurrent race or actual owner project was tested.

## Integrated checks

The whole-unit checks now retain per-member metadata, refuse private names and pin child directories during removal. Both the private-file regression and late_member_after_preflight_survives failed first and passed after the change. The Windows Shell parser test accepts mixed separators after conversion and the native walk recycled the nested file. This does not prove safety for same-size edits with restored metadata, live cloud placeholders or adversarial races between releasing a file and the Shell opening it. Removal can stop partway if a later entry changes. A dependency shipping a private-looking file may now hold back its entire folder.

## PA-8.6 protection and freshness

A real bare repository created with git init --bare under node_modules was offered by Clean before PA-I55. Both modes now keep the entire unit. The Git marker check is repeated in the action engine. Test bare_repository_blocks_the_whole_dependency_tree verifies the exclusion and intact HEAD. A separate junction fixture showed that a linked .NET configuration cannot establish ownership of the outside assembly. Renaming a Gradle marker after review prevented cleanup.

While testing PA-I56 the app was closed between writes to an assembly. The saved estimate stayed at 2 bytes on restart while the review and forced measurement both saw 1048577 bytes. The compiler layout walk now supplies its byte total to the saved stamp. The real Git restart test verified reuse when unchanged and one changed project after the rewrite with no root rescan. This check does not attempt to detect equal-size content changes.
