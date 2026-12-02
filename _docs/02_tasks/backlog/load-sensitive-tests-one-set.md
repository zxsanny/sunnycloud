---
kind: queue-item
order: 400
source: cumulative review of batches 155-157 (C2) and the coverage runs of batches 154-157
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-12-02
scanned:
---
# The load-sensitive tests are one tracked set with a fix each

## Problem
Each full coverage run of batches 154 to 157 stopped on a different test that passes alone and fails when the host is busy
(IO pressure, load above 10): `publish_concurrency`, `race_move_edit`, `db_collector`, `lock`, `schema_state`, `writer_floor`,
`hold_wake::a_hundred_parked_holds`, `sc_db interrupted::a_killed_no_transaction_migration`, `probe_facts playlists_and_concat_files`,
`sharing uniform every_missing_expired_revoked_or_deleted_link_answers_the_same_404`,
`decoder-runner image_bounds an_image_one_column_over_the_pixel_limit_is_refused_in_under_a_second` (a 1 s wall limit that took 4.5 s).
`scripts/ci/check-coverage.sh` stops on any failed test, so the gate gives no number on a busy host.

## Outcome
Each test is classified: a wall-clock limit that is a product requirement stays (and runs in a serial group of its own), a
limit that only guards against a hang takes its duration from config (testing.md: durations come from config) with a generous
value; a DB-concurrency test gets its own database or runs in a nextest group with `threads-required`. `.config/nextest.toml`
carries the groups. One run of `check-coverage.sh` with a second busy process on the host gives the number.

## Code sections
the tests above, `src/.config/nextest.toml`, `scripts/ci/check-coverage.sh`.

## Acceptance checks
`scripts/ci/check-coverage.sh` gives its number with the host load at 10 (a parallel `cargo build` as the load).

## Needs
none

## Constraints
No test is weakened to pass: a limit that is a product requirement keeps its value.
