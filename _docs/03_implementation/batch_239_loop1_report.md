# Batch Report

**Batch**: 239
**Tasks**: AZ-4674_realtime_shared_folder, AZ-4675_server_user_sharing_wiring
**Date**: 2026-12-17
**Tracker**: both In Testing with this commit
**Last cumulative review**: batches 234-236

1. A page that shows a folder of somebody else is told what changes in that folder, and nothing else about the owner (D3).
2. Sharing with users was walked through once on the real server: grant, open, follow, save, end.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4674_realtime_shared_folder | Done | `contracts/src/{feed.rs,tree/watch.rs,tree/shared.rs}`, `02_tree/src/{folder_watch,shared,shared_repo}.rs`, `05_sync_feed/src/{change_feed,notifier}.rs`, `11_http_api/src/realtime/{shared,changes,session,frames,mod}.rs` | 7 in 02, 8 in 11, 1 for the bytes of the frames | None |
| AZ-4675_server_user_sharing_wiring | Done | tests only: `server/tests/{pipeline_shared_folder,api_services}.rs` and their helpers | 1 new, 1 extended | None |

AZ-4675 needed no change of the server's code. The shared ports were wired with AZ-4671, the live folder uses the same ones, and
neither the doctor nor a schema check keeps a list of tables.

## AC Coverage

| AC | Test |
|----|------|
| AZ-4674 AC-1 (pushed within 2 s) | `realtime/shared_folder.rs::a_change_in_the_open_folder_is_pushed_at_the_wake_of_the_owners_feed` (11) |
| AZ-4674 AC-2 (nothing else named) | `shared_watch.rs::a_page_is_told_what_happens_in_its_folder_and_nothing_about_the_rest` (02), `previews_of_files_in_the_open_folder_are_pushed_and_no_others_of_the_owner` (11) |
| AZ-4674 AC-3 (moved out: a removal only) | `shared_watch.rs::an_item_that_leaves_the_folder_is_told_as_gone_and_never_named_again` (02) |
| AZ-4674 AC-4 (stops within 5 s of the end) | `realtime/shared_folder.rs::the_end_of_a_share_is_noticed_without_a_wake_and_nothing_is_pushed_after_it` (11) |
| AZ-4675 AC-1 | `pipeline_shared_folder.rs::a_member_follows_opens_and_saves_into_a_shared_folder_until_the_owner_ends_it` (12) |

## Discovered during implementation

- The web side of the frames moves to AZ-4678, with the page that uses it. The web client ignores frames it does not know.
- A new name of the open folder itself is not pushed; the contract says so.
- An item that was added and moved out again between two looks may stay on the page until the folder is opened again. Telling its id
  would be news about a private item; the contract says so.
- A measurement after a reader's hint: a commit of 500 new files with one name takes 84 s (200 files 8 s), because each file searches
  the free name from number 1. It holds the owner's account lock for that time. Goes to the cumulative review of batches 237-239.

## Deliberate breaks

14 rules were removed one at a time (the reach, the folder, vaults, deleted items, unknown removals, the number of the last change,
the limit, the look without a wake, the ended session, the account and the content of previews, the feed to wait for, closing). All
14 are caught. 8 more for the fixes after the reader's findings (vaults told, told once, deleted here, deleted elsewhere, moved away,
one commit kept whole, more changes, the next part at once): all 8 are caught.

## Code Review Verdict: PASS

`reviews/batch_239_loop1_review.md`.

## Test Suite

The local run of `ci_cd_pipeline.md` passed on 2026-12-17: lint, the migrations applied, reverted and applied again on an
empty database, the static gates, their own tests, 4,390 workspace tests with the coverage gate (89.14%), the server tests with
the features `vault` and `test-clock`, and the web checks. The step that installs Chromium's system packages needs `sudo`, which
this session does not have; the pinned Chromium was already installed, so the steps after it ran on their own.

## Commit

`[AZ-4674] [AZ-4675] Sharing: live updates of an open shared folder`
