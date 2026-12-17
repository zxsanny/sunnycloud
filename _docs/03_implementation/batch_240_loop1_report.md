# Batch Report

**Batch**: 240
**Tasks**: AZ-4676_shared_access_matrix, AZ-4677_web_share_people, AZ-4681_share_ends_at_once
**Date**: 2026-12-17
**Tracker**: all In Testing with this commit
**Last cumulative review**: batches 237-239

1. Ending a share, or making it view only, takes effect at the click. An editor can no longer delay it (owner decision D5).
2. A commit of many files with one name is fast: 500 files take 1.6 s instead of 84 s.
3. The share dialog shares a file or a folder with people.
4. The access test also tries every id of the account that shares something with the caller.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4681_share_ends_at_once | Done | `06_sharing/src/{members,member_repo}.rs`, `02_tree/src/conflict.rs`, `shared/names/src/conflict.rs`, `03_transfer/src/{upload,stage,put_block}.rs`, `contracts/src/sharing/users.rs` | 1 rewritten in 06, 1 in 02, 2 unit tests, the name tests | None |
| AZ-4676_shared_access_matrix | Done | tests only: `11_http_api/tests/it/{matrices,harness}` | 3 extended | None |
| AZ-4677_web_share_people | Done | `web/src/lib/{api,shares}`, `web/src/pages/files/{ShareDialog,RowActions}.svelte`, `share/PeopleSection.svelte` | 6 new, 3 files adapted | None |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4681 AC-1 (the end) | `user_share_rules.rs::the_owners_call_stops_the_writes_that_wait_and_returns_after_the_one_that_runs` (06) |
| AZ-4681 AC-2 (files with one name) | `publish_conflicts.rs::files_of_one_commit_with_one_name_are_numbered_without_a_gap` (02), `conflict.rs::the_next_number_is_found_with_few_lookups_however_many_are_taken` (unit) |
| AZ-4676 AC-1 (outside) | `matrices/idor.rs::another_accounts_id_answers_like_a_random_one_on_every_pair` (11) |
| AZ-4676 AC-2 (new routes) | the same, and `matrices/csrf.rs::every_state_changing_operation_is_checked_or_has_no_cookie_caller` (11) |
| AZ-4677 AC-1 (share) | `ShareDialog.people.test.ts`, "shares a folder with the picked person" |
| AZ-4677 AC-2 (change and end) | `ShareDialog.people.test.ts`, "shows the new access after a change" |

## Measurement

One commit of new files with one name, optimised build, the same test before and after (not part of the repository):

| Files | Before | After |
|-------|--------|-------|
| 50 | 0.23 s | 0.11 s |
| 100 | 1.1 s | 0.31 s |
| 200 | 8.1 s | 0.52 s |
| 400 | 41 s | 1.2 s |
| 500 | 84 s | 1.6 s |

## Discovered during implementation

- One person can use up all database connections with writes that wait. Older than sharing. Backlog:
  `waiting-requests-per-person.md`.
- The log names the sender of a refused upload in the field `account_id`. The log has a closed list of fields, and a second id was
  not worth a new one.
- The dialog was looked at in Chromium, light and dark, at 1200 and 375 px, with a stand-in server. The end-to-end browser suite
  (`web/tests/e2e`) needs the whole stack and was adapted but not run here.

## Deliberate breaks

25 rules were removed one at a time, 13 on the server and 12 in the dialog. 21 were caught at once. Three showed a gap in the tests
of the dialog (a late answer, the typed name, people for a file); the tests were made stricter and catch them now. One changed nothing:
the search finds a lost number by itself, so that code was removed.

## Code Review Verdict: PASS

`reviews/batch_240_loop1_review.md`.

## Test Suite

The local run of `ci_cd_pipeline.md` passed on 2026-12-17: lint, the migrations applied, reverted and applied again on an
empty database, the static gates, their own tests, 4,391 workspace tests with the coverage gate (89.16%), the server tests with
the features `vault` and `test-clock`, and the web checks (1,153 unit tests, 7 browser specs, build, client drift, audit).

- The step that installs Chromium's system packages needs `sudo`, which this session does not have; the pinned Chromium was
  already installed, so the steps after it ran on their own.
- In the first run one browser spec failed: "drops 20 small files and one large file" counts at least two blocks on the wire at
  once and saw one. The machine was loaded by another script of this session (load 39 on 24 cores).
  The whole step passed when it was repeated without that script. Nothing was changed for it.

## Commit

`[AZ-4676] [AZ-4677] [AZ-4681] Sharing: people dialog, ends at once`
