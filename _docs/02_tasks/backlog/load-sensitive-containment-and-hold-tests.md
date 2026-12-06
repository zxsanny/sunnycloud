---
kind: queue-item
order: 500
source: found in batch 161 (AZ-4510 CI parity, host load average 50-60 from other work)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-06
scanned:
---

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
