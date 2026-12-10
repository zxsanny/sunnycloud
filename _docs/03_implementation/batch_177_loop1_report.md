# Batch Report

**Batch**: 177
**Tasks**: AZ-3901_decide_from_disk_pair_worker
**Date**: 2026-12-10
**Tracker**: AZ-3901 → In Testing (read back after the commit)
**Last cumulative review**: batches 174-176; next after batch 179

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3901_decide_from_disk_pair_worker | Done; blackbox legs NOT-RUN | `src/desktop/daemon/src/pair_worker/**`, `local_index` (`PairCheckpoints`, `finish_upload`, `replace_entry`, `entry.staged_key`, `entry.problem`, `batch.pair_id`), key `desktop_sparse_warn_bytes` | 28 new | D22 open, does not block |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Decision pass; editors NOT-RUN | Rename-over, delete-and-recreate, backup swap: one update of the same node, no delete, no copy. Real editors and the share link are IT-14-8 |
| AC-2 | Pass | The echo of a download and a touched file send nothing |
| AC-3 | Pass | Other bytes with the same size and time go up on the downloaded revision |
| AC-4 | Pass | One `move_node`, no upload, no delete |
| AC-5 | Pass | Size picks the way; both edits carry their base; both end `synced`; checkpoint and batch record are gone |
| AC-6 | Pass | Offline files go up once when the server is back; a panic delays only its own pair; unfinished work continues after a restart |
| AC-7 | Server half pass | 198 files of a removed folder and 199 confirmed deletes all carry their base; `EditedSince` keeps the server file and its folder. The file comes back through the feed (AZ-3905); FT-P-12 |

All of it runs against an in-memory server with the rules of the real one (base revisions, taken names, commit receipts). Against the real server: IT tier, NOT-RUN.

## Differences from the spec

- **A move needs the same size and time as well as the same file id.** Linux gives the id of a deleted file to the next new one. Without this, a new private file could take the node of a deleted shared one, and its share link with it. A file that is moved and edited at once is now a new file and a delete.
- A path that cannot be read, or that is reached through a link, is never a delete, and the root check runs before every delete.
- `resume_batches` of sync-core is not used (decision card); an unfinished batch is sent again as it was. Batches older than the server's 48 h receipts can still end as conflict copies.

## Code Review Verdict: PASS

Reviewed inline. Fixed before the commit: the file id reuse above; a worker that woke up without pause while a delete was due and the server was offline; a warning per file and rescan for files behind a link. Four faults put in on purpose showed two missing assertions (a file edited while it is sent, a delete while the root is missing); both are covered now.

## CI

Run 48529012203 (`3ef2c68`) failed on `last_admin_races::with_a_delay_after_the_lock…`: 399.6 ms where the test wants 400. The product was right (one demotion passed). Each call timed itself, and the second one began after the first had the lock. Both now count from one start; the bound is unchanged.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh`, the `vault`, `test-clock` and `test_hold` legs. The first coverage run failed on `a_real_ffmpeg_under_the_file_whitelist_writes_progress_blocks_every_half_second`: under full load a real ffmpeg was silent for over 3 s. It joined the tests that run alone (`src/.config/nextest.toml`), its limit is unchanged, and the second run passed. Windows: daemon clippy clean, whole daemon suite green (112 unit, 13 file-layer).

## Commit

`[AZ-3901] [AZ-3883] Pair worker; Windows autostart needs no admin`

## With this commit: AZ-3883 (Windows autostart spike)

A standard user registers the logon task with no prompt when the trigger names that user. Recorded in 14 §5 and in the task. One real sign-in was left (N10); it passed later the same day, the task is closed, and the test account is removed from the laptop.

## Next: AZ-3902 (directory moves and case rules)
