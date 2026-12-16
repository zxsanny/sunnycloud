# Batch Report

**Batch**: 236
**Tasks**: AZ-4670_transfer_shared_uploads, AZ-4672_http_received_shares
**Date**: 2026-12-16
**Tracker**: AZ-4670 and AZ-4672 In Testing with this commit
**Last cumulative review**: batches 231-233; the next one covers batches 234-236 and is due now

A user can now open what others share with them through the API: list the folder, download files, see thumbnails. With edit
rights they can also create, rename, move and delete folders and files in it. The upload service takes files from such a user
into the owner's folder. Uploads have no routes yet (AZ-4673), and there are no pages (AZ-4677 to AZ-4679).

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4670_transfer_shared_uploads | Done | `src/migrations/20261216120000_add_upload_sender.*`, `03_transfer/src/*` (new: `access.rs`, `shared.rs`), `02_tree/src/shared.rs`, `src/contracts/src/{transfer,tree}/*`, `11_http_api/src/port_error/files.rs` | 11 in `03_transfer` and 1 in `02_tree` on PostgreSQL, the error table | Two tests were too weak, see below |
| AZ-4672_http_received_shares | Done | `11_http_api/src/registry/shared_files/*`, `registry/tree/*` (visibility), `services.rs`, `src/server/src/root/{api,domain}.rs`, `src/web/openapi/openapi.json` and the generated client | 9 over HTTP, the two generated matrices | None |

`PgSharedTree` is wired to the routes here, because the server does not build without it. `PgSharedUploads` follows with its
routes in AZ-4673.

## AC Coverage

| AC | Test |
|----|------|
| AZ-4670 AC-1 | `shared_uploads::people_who_use_the_same_key_never_meet_in_one_upload`, `shared_limits::an_expired_upload_is_started_anew_and_the_others_under_its_key_stay` |
| AZ-4670 AC-2 | `shared_uploads::people_who_use_the_same_commit_id_each_get_their_own_result`, `shared_limits::an_old_result_is_deleted_and_the_owners_newer_one_with_its_commit_id_stays` |
| AZ-4670 AC-3 | `shared_limits::one_person_at_the_limit_of_parallel_blocks_does_not_stop_the_owner`, `one_person_at_the_limit_of_open_uploads_does_not_stop_the_others` |
| AZ-4670 AC-4 | `shared_uploads::a_file_moved_out_during_an_upload_is_saved_as_a_new_file_in_the_share`, `a_file_moved_out_during_the_commit_is_saved_as_a_new_file_in_the_share` |
| AZ-4670 AC-5 | `shared_uploads::a_share_that_ends_or_turns_to_view_only_stops_the_uploads_under_way` |
| AZ-4670 AC-6 | `shared_limits::starts_of_several_people_at_once_never_reserve_more_than_the_owner_has` |
| AZ-4672 AC-1 | `sharing::received::a_shared_item_answers_as_the_owners_own_routes_do`, `a_thumbnail_is_made_of_the_file_02_answered` |
| AZ-4672 AC-2 | `sharing::received::a_shared_web_page_is_an_attachment_and_only_the_revision_02_answered_is_opened` |
| AZ-4672 AC-3 | `sharing::received::an_ended_share_and_an_item_outside_the_share_answer_the_same_404_and_serve_nothing` |

## Deliberate breaks

19 rules were removed one at a time and the tests run each time. Two removals went unnoticed at first: a member could use a
file staged by somebody else, and the reaper of one upload could take another person's upload with the same key. Both tests
were strengthened, and now all 19 are caught.

## Code Review Verdict: PASS_WITH_WARNINGS

`reviews/batch_236_loop1_review.md`. An independent reader went through all the sharing code and found no way around a share.
Two Medium findings stay open and go to the owner: an editor who writes without a pause can hold off the end of the share,
and after a conflict on a file shared on its own the member cannot save. Five are Low.

## Test Suite

The local run of `ci_cd_pipeline.md` passed on 2026-12-16: lint, the migrations applied, reverted and applied again on an
empty database, the static gates, their own tests, 4,368 workspace tests with the coverage gate, the server tests with the
features `vault` and `test-clock`, and the web checks (1,148 unit tests, the browser specs, the build, the notices, the API
client, the audit). Four things differ from a clean run:

- The leg with `test-clock` failed at first: five tests refused to start, because the author had created another database on
  the test server at that moment for the check of finding 2. The database was removed and the leg passed.
- The coverage gate reports 86.46% (batch 235: 88.23%). The local build folder holds test programs of older builds, whose
  code counts as not run. With the current programs alone, `03_transfer` has 95.29%
  (`_docs/gotchas/old-test-programs-lower-the-local-coverage.md`).
- After that run `start_support.rs` was shortened from 504 to 499 lines. The lint and the 228 tests of `03_transfer` ran
  again.
- The step that installs Chromium's system packages needs `sudo`, which this session does not have. The pinned Chromium was
  already installed, so the steps after it ran on their own.

## Commit

`[AZ-4670] [AZ-4672] Sharing: open and change files, uploads of members`
