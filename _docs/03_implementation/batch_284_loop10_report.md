# Batch Report

**Batch**: 284
**Tasks**: AZ-4731_google_drive_folder_picker (pick Drive folders to import), AZ-4732_google_drive_revoke_at_erase_and_audit (revoke the Google grant when an account is erased; audit connect and disconnect)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4731_google_drive_folder_picker | Done: `GET /api/v1/imports/google-drive/folders?parent=`, the 03 service and Google read, the picker on the Choose card | contracts, 03, 11, web, 2 contract docs | 2 unit (ids, sort), 1 listing + 1 plan (a missing chosen folder is listed as skipped), 2 PostgreSQL (the picker through the service, a malformed id refused at start and as a parent with no call to Google), 2 HTTP, 2 port-table rows, the folders case in the security matrices, 5 web picker tests | 2 review nits fixed |
| AZ-4732_google_drive_revoke_at_erase_and_audit | Done: the purger revokes the grant of an erased account first; connect and disconnect each write one audit event in their transaction | contracts, 01, 07, server wiring, 2 docs | 5 on PostgreSQL in 01, 2 in 07 | 1 review nit skipped (below) |

## Code Review Verdict: PASS_WITH_WARNINGS

Four nits, no higher finding:

1. Start accepted folder ids no Drive id can be. **Fixed**: `start` refuses them with `FolderInvalid` (test
   `a_start_with_a_folder_id_drive_could_not_have_made_is_refused_and_no_run_exists`).
2. `folders()` maps every Google refusal to `FolderNotFound`. **Kept**: for the picker a refused folder cannot be
   opened, which is what the person is told either way.
3. The subfolder read stopped at 10 pages (10,000 folders) with no trace. **Fixed**: a warning is logged at the cap.
4. A failed audit insert at connect leaves the new Google grant unrevoked. **Skipped**: revoking at Google cancels the
   whole grant, including an older one that may still be stored, and an audit insert that fails inside the same
   transaction means the database is failing; the next connect replaces the grant.

## Test Suite

- Focused, on PostgreSQL 18: identity `google_drive_erase` 5, `google_drive` 10, `provider_link` 5,
  `identity_audit` 2, `account_finalize` 4; admin purger 7; transfer `import::drive` unit 43 and `drive_` 23;
  http-api `google_drive errors:: openapi` 39. All passed.
- Web: vitest of the import pages 46, `svelte-check` 0/0, eslint clean.
- CI-parity on zxstation: rust-lint 9/9 PASS (after rows 5 and the psql `-f` wrapper fix in the gotcha), the vault,
  test-clock and test-hold legs PASS, the five supply-chain checks PASS; coverage on a private PostgreSQL with 400 connections (gotcha
  `ci-parity-tools-are-not-on-the-default-path.md`): 4731 tests, 4730 passed, 1 timing test of `sync-core`
  (`request_retry`) failed under load and passed alone 8/8; gate PASS (overall 87.83%, every critical path at 90% or
  more, `port_error` 95.67%); the web job PASS (1363 unit tests, 9 browser specs, OpenAPI drift and client, audit).
  This also covers the web tests of batches 282 and 283, never run on the Mac.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | "Has subfolders" next to each folder | AZ-4731 outcome 1 | Dropped: Drive cannot say it without one more read per folder; the step-in button opens an empty list instead | clear |
| 2 | The label of a chosen folder Google no longer has | AZ-4731 outcome 4, batch 283 row 4 | Listed as skipped under "Google Drive folder <id>" with the reason "the folder is no longer in your Google Drive": the name is not known once the folder is gone | clear |
| 3 | A Google refusal while listing a folder | AZ-4731 errors | Shown as "folder not found" (review nit 2) | clear |
| 4 | A grant revoke that fails at erase | AZ-4732 outcome 1 | Logged as a warning; the row is deleted and the erase goes on (Google drops unused grants after six months) | clear |
| 5 | Workspace clippy failed on `dev`: `02_tree/tests/tree/real_support.rs` built `TransferConfig` without the five Drive fields of batch 280 (the Mac could not run workspace clippy) | CI-parity gate | Fixed in this batch with the same test values as `03_transfer` | clear |
| 6 | The new folders route had no case in the CSRF and coverage matrices (`matrices/samples.rs`) | CI-parity gate (coverage leg) | Case data added; the 11 matrix tests pass | clear |

## Commit

`[AZ-4731] [AZ-4732] Drive folder picker, revoke at erase, audit`. Body: one line + `Loop: 10`.

## Tracker

AZ-4731 and AZ-4732 to In Testing after the commit.

## Next: feature assessment round 2 for loop 10.
