# Batch Report

**Batch**: 176
**Tasks**: AZ-3894_watcher_scanner_settler_rules
**Date**: 2026-12-10
**Tracker**: AZ-3894 → In Testing (read back after the commit)
**Last cumulative review**: batches 174-176 (`cumulative_review_batches_174-176_loop1_report.md`, with this commit)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3894_watcher_scanner_settler_rules | Done; blackbox legs NOT-RUN | `src/desktop/daemon/src/local_changes/**`, `PlatformFs::is_network`, `LocalIndexStore::entries`, key `desktop_wake_gap` | 15 new, 1 by hand | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass | One release at 700 ms on `ManualClock` |
| AC-2 | NOT-RUN | Needs uploads (AZ-3901 and later); IT-14-1 |
| AC-3 | Pass | The rule matrix, the default excludes, a case-insensitive pair |
| AC-4 | Local half pass | The scanner and the hints never report an excluded path, new or gone. The server half needs the applier (AZ-3905); IT-14-4 |
| AC-5 | Pass | `RulesInvalid{line: 3}`; parsing never touches the active rules |
| AC-6 | Pass on `ManualClock` | One rescan each for start, interval, a 30-minute and a 5-minute sleep, lost events and a watcher error. The real suspend (IT-14-12) is NOT-RUN |
| AC-7 | Fallback pass; load leg NOT-RUN | Real inotify limit of 512 in a user namespace: reported at start and for a folder made later. The 30 changes and the idle CPU need the whole daemon (NFT-RES-40) |
| AC-8 | By design; PT-14-1 NOT-RUN | Faster than the rescan timer runs only the wake tick: two clock readings every 30 s, no disk. A scan of 101,010 paths takes 0.42 s (debug build, warm cache, empty index) |
| AC-9 | Pass | Real watcher on Linux and Windows |

On Windows the first listing of a folder after a change in it makes NTFS write the folder's time stamp, which is reported once as a change of the folder. Hints about a folder the index already knows are dropped, so nothing comes of it.

## Code Review Verdict: PASS

Reviewed inline. Fixed before the commit: paths waiting to settle survived a rule change that excludes them; a Windows share was not recognised; a pair that once hit the watch limit stayed without a watcher until a restart.

`ignore` accepts an unclosed `[` as plain text by default; it is refused here, so that AC-5 holds.

New dependencies: `ignore` 0.4.35, and the first use of `notify` 8.2.1 (ADR 012). `notify` is CC0-1.0, which the licence check did not allow: `src/deny.toml` got an exception for this one crate.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `rust-lint.sh`, `check-coverage.sh`, the `vault`, `test-clock` and `test_hold` legs. `audit.sh` failed on the licence of `notify` and passed after the exception; nothing else changed in between. Windows: daemon clippy clean, whole daemon suite green (83 unit, 13 file-layer).

## Commit

`[AZ-3894] Local changes: watcher, scanner, rules and settle`

## Next: the Windows spikes AZ-3883, AZ-3884, AZ-3886
