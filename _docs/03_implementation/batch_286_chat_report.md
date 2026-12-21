# Batch Report

**Batch**: 286 (chat task of 2026-12-21, no loop)
**Tasks**: AZ-4734_space_limit_per_server (the owner can cap what all files of sunnycloud take on a server)
**Date**: 2026-12-21

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4734_space_limit_per_server | Done: `SUNNYCLOUD_BLOB_SPACE_LIMIT` on the main server; the writer and the shared free space use one figure; the Quotas page names it | config, contracts, 04, 07a, 07, 11, 12, web, examples, docs | 1 unit and 1 writer test in 04, 11 admin answer, 1 web | none open |

## Decision

A setting per server, as the data servers have, and not a value the admin page changes: no table, no push to other machines, and
each machine's owner decides. Undone by removing the setting.

## Code Review Verdict: PASS

- Fixed before the tests ran: the recount in the background could have waited for its own lock (`refresh`).
- Security: no new route or input; the limit is shown only in the admin list. The free space a person without a limit sees is now
  the smaller figure. The recount runs at most every 30 s, so refused uploads cannot make the server walk its disk all the time.

## Test Suite

- Rust, CI-parity: rust-lint 9/9 and the five supply-chain and SQL checks PASS. 4,739 tests with coverage: 4,725 passed, 14 failed
  and passed on the re-run: `command_config` (the new key was missing from the lists of keys 04 reads: fixed) and 13 of the desktop
  settings client (its socket path was too long under this run's `TMPDIR`; 113 of 113 pass without it). Coverage gate PASS.
- Feature legs: vault 291 of 291 (`pipeline_data_servers` stopped twice with its data in a nearly full `/tmp`, below the data
  server's 10 GiB floor, and passes in 12 s on the big disk). test-clock: the four binaries CI runs PASS (8 tests); the wider run of
  the whole package was stopped at 131 passed, 0 failed, when the owner asked for the crucial tests only (2026-12-21).
- Web: eslint, prettier, svelte-check clean; 1,366 unit tests; OpenAPI snapshot and client regenerated.
- On the local stack with `ACC_SPACE_LIMIT=50GiB`: 53.7 GB free for everyone instead of the disk's space; a 30 GB upload counted at
  once (23.7 GB left); a second one 507 `free_space_floor`; the Quotas page names the limit. 4/4.

## Commit

`[AZ-4734] A space limit per server for the whole installation`

## Tracker

AZ-4734 to Done after the release.
