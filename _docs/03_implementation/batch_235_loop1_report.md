# Batch Report

**Batch**: 235
**Tasks**: AZ-4668_tree_shared_commits, AZ-4671_http_share_management
**Date**: 2026-12-16
**Tracker**: AZ-4668 and AZ-4671 In Testing with this commit
**Last cumulative review**: batches 231-233; the next one is due after batch 236

A signed-in user can now share a file or folder with another user through the API: find the person by name, let them view or
edit, see who has access, stop sharing, see what others share, and give a share up. The file tree can store what an editor
saves. Opening a shared folder and uploading into it have no routes yet (AZ-4670, AZ-4672, AZ-4673), and there are no pages.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4668_tree_shared_commits | Done | `src/migrations/20261216110000_add_revision_author.*`, `02_tree/src/{publish,publish_file,publish_repo,conflict,shared,shared_repo}.rs`, `src/contracts/src/tree/{publish,shared}.rs` | 8 on PostgreSQL | Review finding 1, fixed |
| AZ-4671_http_share_management | Done | `11_http_api/src/registry/user_shares/*`, `port_error/services.rs`, `services.rs`, `src/server/src/root/{api,domain}.rs`, `src/web/openapi/openapi.json` and the generated client | 5 over HTTP, the error table, the two generated matrices | None |

`PgUserShareService`, `PgSharedTree` and `PgShareGuard` are wired here and not with AZ-4675, because the server does not
build without the ports the routes call. AZ-4675 says so now.

## AC Coverage

| AC | Test |
|----|------|
| AZ-4668 AC-1 | `shared_commits::a_save_outside_the_shared_folder_fails_as_for_a_random_id_and_changes_nothing` |
| AZ-4668 AC-2, AC-4 | `shared_commits::a_members_save_names_the_member_and_uses_the_owners_storage` |
| AZ-4668 AC-3 | `shared_commits::a_save_brings_back_deleted_folders_below_the_shared_folder`, `a_save_never_brings_back_the_shared_folder_or_a_folder_above_it` |
| AZ-4668 AC-5 | `shared_commits::a_viewer_or_a_member_whose_share_ended_saves_nothing` |
| AZ-4671 AC-1 | `sharing::users::an_owner_finds_a_person_…`, `a_member_sees_the_items_…`, `a_device_token_gets_403_from_every_route_and_reaches_no_service` |
| AZ-4671 AC-2 | `sharing::users::each_refusal_of_a_grant_has_the_status_and_code_of_the_contract`, `a_malformed_request_is_400_and_reaches_no_service`, `errors::port_table` |

**Deliberate breaks:** 7, each found by a test: without the check of the file on a save, with the deleted shared folder
allowed, without the author, with the member's device data stored, a device token allowed on one route, the two ids of `end`
swapped, and another code for an unknown person.

## Code Review Verdict: PASS

`reviews/batch_235_loop1_review.md`: one Medium finding (a member could write the owner's device data), fixed with a test.

## Test Suite

The local run of `ci_cd_pipeline.md` passed on 2026-12-16: lint, the migrations applied, reverted and applied again on an
empty database, the static gates, their own tests, 4,347 workspace tests with the coverage gate (88.23%, every critical path
above its minimum), the server tests with the features `vault` and `test-clock`, and the web checks (1,148 unit tests, the
browser specs, the build, the notices, the API client, the audit). Two things differ from a clean run:

- In the first run `volume_floor::the_free_space_floor_holds_against_concurrent_starts` failed. `/tmp` is shared by the whole
  machine, and another session was compiling there: its free space moved by about 290 MB within a second, and the test allows
  about 124 MB. Nothing in the test or the product was changed; the whole leg ran again and passed
  (`_docs/gotchas/tmp-is-a-shared-tmpfs-with-a-quota.md`).
- The step that installs Chromium's system packages needs `sudo`, which this session does not have. The pinned Chromium was
  already installed, so the steps after it ran on their own.

## Commit

`[AZ-4668] [AZ-4671] Sharing: members save files, routes to share`
