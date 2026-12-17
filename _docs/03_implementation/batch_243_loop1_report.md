# Batch Report

**Batch**: 243
**Tasks**: AZ-4682_people_with_one_name
**Date**: 2026-12-17
**Tracker**: In Testing with this commit
**Last cumulative review**: batches 240-242

1. Two people with one name are shown with the day their account was made, in the list to pick from and among those who have access.
2. When both joined on one day, the time is shown too.
3. A name that exists once looks as before, and the server does not send its date.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4682_people_with_one_name | Done | 01 `account_repo.rs`, 06 `members.rs`, 11 `user_shares/wire.rs`, contracts `people.rs` and `users.rs`, `web/src/lib/shares/itemPeople.svelte.ts`, `web/src/lib/format/date.ts`, `web/src/pages/files/share/PeopleSection.svelte` | 4 new, 6 files adapted | None |

## AC Coverage

| AC | Test |
|----|------|
| AC-1 (told apart) | `people.rs` (01), `user_shares.rs` (06), `sharing/users.rs` (11), `ShareDialog.people.test.ts` (day, time on the same day, the share goes to the picked one) |
| AC-2 (nothing more is told) | `people.rs` (01): no date for a name that one account has; the dialog tests with single names |

## Discovered during implementation

- The server decides whether a name exists twice. The browser cannot: the list to pick from ends at 20 names, and the people with access
  come in another answer.
- The web app had the same date-and-time format in two places. Both use `formatDateTime` now.
- Looked at in Chromium, light and dark, at 1200 and 375 px, with a stand-in server.

## Deliberate breaks

Eight rules were broken one at a time, three on the server and five in the web app. The tests caught each one.

## Known limits

- Names that only look the same, for example with a Latin letter in a Cyrillic name, count as different.
- The page "Shared with me" and the move dialog show names without the date.
- Two accounts of one name that were made in the same minute still look the same.

## Code Review Verdict: PASS
`reviews/batch_243_loop1_review.md`.

## Test Suite

Every local check of `ci_cd_pipeline.md` ran on the finished code. Passed on 2026-12-17:

- server: lint, 4,485 workspace tests with the coverage gate, migrations, the vault and test-clock builds;
- the pinning, licence, SQL and database gates and the script tests;
- web: typecheck, lint, 1,246 unit tests, 9 browser specs, build, client drift, audit.

The step that installs Chromium's system packages needs `sudo`, which this session does not have; the steps after it ran on their own.
The whole-stack browser suite (`tests/run.sh --profile web`) did not run for this batch.
