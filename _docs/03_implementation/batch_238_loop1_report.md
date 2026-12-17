# Batch Report

**Batch**: 238
**Tasks**: AZ-4680_share_end_and_late_save
**Date**: 2026-12-17
**Tracker**: AZ-4680 In Testing with this commit
**Last cumulative review**: batches 234-236

Two fixes that the owner chose on 2026-12-17 after the security read of the sharing code.

1. Ending a share, or making it view only, gets its turn even when the other person saves without a pause.
2. When a single file is shared and both people change it, the next save of the other person is kept. Before, it was refused.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4680_share_end_and_late_save | Done | `06_sharing/src/members.rs`, `02_tree/src/{shared,publish}.rs`, the doc comments of the ports | 1 in 06 (both calls of the owner), 1 new and 1 extended in 02, 1 in 03 | None |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4680 AC-1 | `user_share_rules::the_owners_call_gets_its_turn_before_a_write_that_came_later` |
| AZ-4680 AC-2 | `shared_uploads::a_save_after_a_conflict_on_a_shared_single_file_goes_to_that_file` (03), `shared_commits::every_base_names_the_shared_file_when_a_file_is_shared_on_its_own` (02), `shared_commits::a_shared_file_takes_new_content_and_its_conflict_copy_stays_outside_the_share` (02) |

## Discovered during implementation

none

## Deliberate breaks

Seven rules were removed one at a time. The first version of the test for AC-1 missed two of them, the lock in `end` and the one
in `grant`: its first write already held the share row, so the owner's call waited there and still came first. The test now starts
the owner's call while the first write holds the account lock only. All seven are caught.

## Code Review Verdict: PASS

`reviews/batch_238_loop1_review.md`.

## Test Suite

The local run of `ci_cd_pipeline.md` passed on 2026-12-17: lint, the migrations applied, reverted and applied again on an
empty database, the static gates, their own tests, 4,373 workspace tests with the coverage gate (89.10%), the server tests with
the features `vault` and `test-clock`, and the web checks. The step that installs Chromium's system packages needs `sudo`, which
this session does not have; the pinned Chromium was already installed, so the steps after it ran on their own.

## Commit

`[AZ-4680] Sharing: the end gets its turn, late saves are kept`
