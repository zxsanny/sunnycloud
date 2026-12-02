# Decoder services restart unless stopped

**Task**: AZ-4427_decoder_compose_restart_unless_stopped
**Name**: Decoder services restart unless stopped
**Description**: Both decoder services of the dev and test stacks run with restart: unless-stopped
**Complexity**: 2 points
**Dependencies**: AZ-3741, AZ-3865
**Component**: 10 decoder (compose)
**Tracker**: AZ-4427
**Epic**: AZ-3621
**Note**: WAIVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): `src/decoder/tests/container/variants.rs` (the compose-flags case) was deleted; the restart policy is Docker's.
**Ref**: backlog `compose-decoder-restart-unless-stopped`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `compose-decoder-restart-unless-stopped`

## Problem
After a hostile-class outcome the decoder runner sends its typed reply and exits, and Compose is meant to restart the
container with clean memory (`_docs/02_document/components/10_decoder/description.md:43`, `:93`; the `x-hardened`
anchor of the outline in `_docs/02_document/deployment/containerization.md` carries `restart: unless-stopped`). The dev
file's `x-hardened` anchor (`deploy/compose/compose.dev.yml:19-22`) has no restart policy, and neither do the decoder
services of `tests/compose.test.yml` (`decoder-interactive`, `decoder-general`). So in those stacks a hostile upload
leaves the decoder stopped, and the e2e case `test_a_hostile_class_decoder_exit_is_restarted_by_compose` stays NOT-RUN.
The H3 container suite (AZ-3865) starts its own containers and does test the restart. The MVP runs the decoder as a host
process and is not affected.

## Outcome
Both decoder services of the dev and test stacks run with `restart: unless-stopped`; the e2e restart case runs and
passes; `src/decoder/tests/container/variants.rs` (the compose-flags case) also asserts the restart policy.

## Code sections
`deploy/compose/compose.dev.yml` (decoder services, or the `x-hardened` anchor if every hardened service should get it,
as the outline says), `tests/compose.test.yml`, the e2e-ctl `process-kill` actions in `tests/` (they use `compose kill`
and `start`: check that a manual kill still leaves the container exited, as the worker suites expect),
`src/decoder/tests/container/variants.rs`.

## Acceptance checks
- `docker compose config` of both files shows `restart: unless-stopped` on both decoder services.
- The core stack suite and the H2 worker suite (`tests/run.sh --profile core`, `--profile h2`) stay green, including
  the e2e-ctl kill and start cases.
- The e2e case for the hostile-class restart runs (no longer NOT-RUN) and passes: `hello` answers again within 30 s.

## Needs
none

## Constraints
Do not change the MVP compose file (`deploy/compose/compose.mvp.yml`); it has no decoder container.

## Status (batch 155, 2026-12-01)

Built: `restart: unless-stopped` on `decoder-interactive` and `decoder-general` in `deploy/compose/compose.dev.yml` and `tests/compose.test.yml` (per service, not the `x-hardened` anchor, which api, worker and the one-shots share); `variants.rs` asserts it. Acceptance check 3 (the e2e hostile-class restart case runs) is **not met**: the case is skipped because `tests/` has no fixture that makes the shipped decoder exit hostile-class (an oversized PNG may do), not for lack of the policy. Filed as backlog `e2e-hostile-class-decoder-restart-trigger`; the H3 suite (`it_watchdog.rs`) proves the restart.
