# Cumulative Code Review

**Batches**: 256-258 (AZ-4519 dated copies; AZ-4520 parts 1-2: the data server's status, the main server's board) | **Date**: 2026-12-18 | **Verdict**: PASS

## Findings

None open. The batch reviews fixed seven findings (three High).

## Checked across the batches

- **Every alarm has one source**: `DatedCopyFailed` from `DatedCopyStep::alarm` (256); `CopyBehind`, `DamagedCopy`, `SpaceFull` from the tally, the self-check pass and the copy step (257); `DatabaseBehind` from `LagWatch` (255); `MassDeleteFreeze` and `ClockSkew` from the removal keeper (167); `NoContact` and `ReleaseDiffers` judged by the main server (258), which replaces the data server's own view of contact. The run loop passes each into `StatusInputs` (AZ-4521).
- **Same names on both ends**: alarm codes travel by `AlarmCode::name` and are read back by `from_name`; a code the main server does not know is passed over, and the release difference shows anyway.
- **Ids and counts only**: the report, the stored row, the admin answer, the health item and the check-in carry ids, counts, times and the release; no file name, no address, no secret.
- **Readiness untouched**: the board is a health contributor; readiness stays `database` and `scheduler_alive` (AC-5).
- **Dated copies and the standby**: `hot_standby_feedback` keeps a long `pg_dump` on the replica from being cancelled; the dump reads over the standby's private socket; nothing writes to the replica.

## Left for part 3 and wiring

The check-in call (D14) and the data server's report call on the link (batch 259); composition in the run loop and `HealthContributors` (AZ-4521).
