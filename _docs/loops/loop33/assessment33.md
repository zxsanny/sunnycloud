# Feature assessment — loop 33

loop: 33
feature: small-file-downloads
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-23
**Implement pass**: `_docs/03_implementation/batch_AZ-4785_loop33_report.md`
**Verdict**: COMPLETE — 9 covered / 2 out-of-scope / 0 gap-clear / 0 gap-unclear
`scenarios.md` absent: the two specs were written without one.

Tests: S = `change_applier/tests/stops.rs`, L = `tests/local_changes.rs`, R = `tests/rows.rs`, V = `sync-core/tests/download_verified.rs`, W = smoke walk.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | A new device downloads 2,000 small files three times faster | covered | AC-1; batch report; `AT_ONCE` |
| S2 | Content that is wrong, or not synced, never gets the name | covered | AC-2; S; `settle`, `put_in_place` |
| S3 | The daemon is killed at any step | covered | AC-3; S, W; `start::recover` |
| S4 | The user makes or changes the file meanwhile | covered | AC-4; L, W; `put_in_place` |
| S5 | One of many files cannot be downloaded | covered | AC-5; S; `is_about_this_file` |
| S6 | One large file | covered | AC-6; batch report |
| D1 | Many large files at once (found while measuring) | covered | AC-6, memory bound; V; `LARGE_AT_ONCE` |
| D2 | The server goes away with 32 downloads under way | covered | S; `download_all` |
| D3 | Phones use the same client | covered | V; at most 4 large files, as before |
| D4 | One large file uses a third of the link | out-of-scope | AZ-4786 names small files only; `backlog/large-file-download-speed.md` |
| D5 | The folders are listed twice, one after the other | out-of-scope | "Stop when AC-1 is met"; `backlog/hygiene.md` entry 4 |
