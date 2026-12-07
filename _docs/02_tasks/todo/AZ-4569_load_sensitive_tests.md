# Five tests that fail only on a heavily loaded host

**Task**: AZ-4569_load_sensitive_tests
**Name**: Five tests that fail only on a heavily loaded host
**Description**: Make five wall-clock or shared-state sensitive tests robust under host load, without loosening product limits
**Complexity**: 3 points
**Dependencies**: none
**Component**: 10 decoder (tests), 05 sync_feed (tests), server (tests)
**Tracker**: AZ-4569
**Epic**: AZ-3621
**Ref**: backlog `load-sensitive-containment-and-hold-tests`

The Problem and Code sections below are the backlog item's own; the acceptance checks are this task's ACs.

## Acceptance checks
- AC-1: `containment::an_escaped_descendant_is_dead_within_a_second...` no longer fails from host load: its binary runs alone (nextest group) or its bound is relative to a measured baseline; the product's own kill bound is unchanged.
- AC-2: `hold_exhaustion::thousand_reads_of_one_principal...`: the cause of `Unavailable` under load is named in the report, and the test no longer starves (its own pool size or acquire timeout, or a run-alone group); the hold cap it proves is unchanged.
- AC-3: the decoder test helper skips heartbeat `Alive` events while it waits for a reply, after checking that the protocol allows a heartbeat before a reply (cite it); `video_kills` passes.
- AC-4: `probe_bounds::a_photo_probe_is_a_header_read...` compares a measure host load cannot skew (best of several runs of each side, CPU time, or bytes read) and still fails if the 12 MP probe decodes the image.
- AC-5: `migrate_interrupted::migrate_killed_while...` counts migrator backends of its own database only (`datname` and role).
- AC-6: the five tests pass; the crates' other tests stay green.

## From backlog `load-sensitive-containment-and-hold-tests`

# Two tests fail under a heavily loaded host

On 2026-12-06 one full coverage run (3,744 tests) failed two tests while the host's load average was 50 to 60 from
other projects; both passed in the full run before and alone afterwards at the same load:

- `decoder-runner::containment an_escaped_descendant_is_dead_within_a_second_of_the_tool_ending_and_cannot_read_the_next_job`
  (`src/decoder/tests/containment.rs:277`): the descendant died after 1.18 s against a 1 s bound. The binary is not in a
  run-alone group of `src/.config/nextest.toml`.
- `sunnycloud-sync-feed::hold_exhaustion thousand_reads_of_one_principal_and_ten_thousand_of_a_hundred_stay_at_four_each_in_bounded_memory`
  (`src/components/05_sync_feed/tests/hold_exhaustion.rs:211`): `Err(Unexpected(Unavailable))`; it is already in a heavy
  group (`nextest.toml:66`).

Fix as the project does for wall-clock-bound tests: make the bound relative to a measured baseline, or run the binary
alone (`nextest.toml`), never by loosening the product's own limit. Find first why the hold read answers "Unavailable"
under load (a pool or acquire timeout) before choosing.

Batch 163 (2026-12-06, load average about 80): `hold_exhaustion` failed again, and a third test joined:

- `decoder-runner::video_kills an_unknown_params_version_is_a_protocol_mismatch_for_a_still_and_a_plan_and_the_runner_keeps_serving`:
  panicked at `src/decoder/tests/common/mod.rs:370` with "expected a response, got Reply(Event(Alive))". The test
  helper takes the next message as the response; under load the runner's heartbeat (`Alive`) can come first. Fix in the
  helper: skip `Alive` events while waiting for a response (a test-side race, not a product bug, unless the protocol
  says no heartbeat may precede a reply: check that first).

Batch 164 (2026-12-06, load average about 45): `containment` failed again (1.05 s against 1 s), and a fourth test
joined; both passed alone at load 10:

- `decoder-runner::probe_bounds a_photo_probe_is_a_header_read_that_matches_the_file_is_fast_and_does_not_grow_the_runner`:
  panicked at `src/decoder/tests/probe_bounds.rs:123` ("jpeg 12 MP: 479 ms against 289 ms for 640x480"). It compares
  the wall time of a 12 MP probe with a 640x480 probe, so host load landing on one of them fails it. Fix: compare
  bytes read or CPU time instead of wall time, or take the best of several runs for both sides.

Batch 165 (2026-12-06, load average about 74): a fifth test, passed alone in 1.4 s:

- `sunnycloud-server::migrate_interrupted migrate_killed_while_a_migration_waits_leaves_it_unapplied_and_serve_refuses`:
  panicked at `src/server/tests/migrate_interrupted.rs:193` ("the killed migration's backend never ended") after its
  deadline. It counts every `sunnycloud_migrator` backend in `pg_stat_activity` of the shared test cluster, so another
  test migrating its own database at the same time keeps the count above zero. Fix: filter on the test's database
  (`datname`) as well as the role.

Batches 168 and 169 (2026-12-06, load average 35 to 96 from other projects on the host): `hold_exhaustion` failed in the
coverage run of both batches with the same `Err(Unexpected(Unavailable))` after about 80 seconds; run alone it passes in
under 4 seconds, also at load 33. In batch 168's first run 23 other timing-sensitive tests in unrelated components failed
too; its re-run at lower load passed. The pool in this test starves when the instrumented run keeps many database tests
going at once, so a fix belongs to the test (its own pool and timeout) rather than a re-run.
