# Batch Report

**Batch**: 185
**Tasks**: AZ-4611_sync_batch_replay_unchanged (queue item found in the design of AZ-3901)
**Date**: 2026-12-10
**Tracker**: AZ-4611 → In Testing (read back after the commit)
**Last cumulative review**: batches 183-185 (`cumulative_review_batches_183-185_loop1_report.md`, with this commit)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4611_sync_batch_replay_unchanged | Done; the real-server case NOT-RUN | `src/sync-core/src/small/run.rs`, `client.rs`; `src/mobile_backup/src/backup/mod.rs`; `src/desktop/daemon/src/pair_worker/{server,uploads}.rs` | 3 new, 3 rewritten, 1 replaced | None |

| Check | Result | Evidence |
|-------|--------|----------|
| Ten files, answer lost, one deleted and one edited | Pass | `a_photo_deleted_and_one_edited_before_the_replay_cost_no_result_and_no_second_copy`: ten results stored, only the edited photo is uploaded again |
| The saved batch is sent unchanged, nothing is staged first | Pass | `small_upload_batch.rs`, kills after the record, after 150 stagings and after the commit: 300 files, no duplicate |
| What the server lost goes up in a new batch | Pass | The same, and `photos_the_server_lost_before_the_commit_are_uploaded_by_the_same_run` |
| The same against the real server (IT-13-7) | NOT-RUN | Adapted and compiled; it needs the Docker test stack (owner, 2026-12-02: no integration suites) |

## Design

The queue item said sync-core should stage the lost members again. It does not need to: both hosts already keep a file
pending when its entry answers `upload_session_gone`, and upload it in the same run. So `resume_batches` became shorter
(no file resolver, no second staging path), and the desktop worker's own copy of the replay is gone.

## Known limit, unchanged

A server keeps the answer of a batch for 48 hours. A device that lost the answer and was off longer uploads those files
again and gets conflict copies; `client_protocol.md` 2.4 says to list the folder instead. Queued:
`_docs/02_tasks/backlog/hygiene.md`.

## Code Review Verdict: PASS

Reviewed inline.

## Test Suite

CI-parity, first run: two legs failed, neither on the changed code.

- `check-pinning`: a container file of the trials of batch 184, kept in the ignored `e2e-results/`, names an image without
  a digest. The file is packed into an archive now.
- `check-coverage.sh`: 4,073 of 4,074 passed. The blobstore health test
  (`the_probe_and_the_contributor_report_unavailable_rows...`) sets a floor 64 MiB above the free space, and other tests
  freed more than that meanwhile. It runs alone now, like `volume_floor` and `writer_floor` (`src/.config/nextest.toml`);
  the test itself is unchanged.

Second run (pinning, licence, SQL checks, lint, coverage with the whole suite): PASS, 4,074 tests passed, 68 skipped.
The legs `audit`, `vault`, `test-clock` and `test_hold` passed in the first run; only the test runner's settings changed
after it.

The gate script of this session answered 0 although legs had failed; it returns the failure now. Windows was not run: the
change has no platform code.
