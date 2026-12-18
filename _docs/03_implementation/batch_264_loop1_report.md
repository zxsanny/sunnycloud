# Batch Report

**Batch**: 264
**Tasks**: AZ-4521_pipeline_second_data_server (part 5: check-in on every machine, stale stages, operations docs)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 259-261

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Check-in key | `shared/config/src/table.rs`, `21/src/config.rs`, `command_config.rs` | `check_in_url` (was `data_server_check_in_url`): one key for any machine |
| Main check-in | `21/src/status/main_check_in.rs`, `check_in.rs`, `server/src/root/lists.rs` | `MainCheckIn` janitor, every minute, only when `check_in_url` is set (AC-2: no new janitor without it); `CheckInMessage::from_site` adds every data server's alarm counts; an unread status is `status_unknown`, never "all well" |
| Stale stages | `04/src/orphan_sweeper/mod.rs`, `21/src/role/*`, `root/data_server_role.rs` | `OrphanSweeper::stages_only`: a data server's volume is swept of stale staging files only (its held copies have no row); the run loop sweeps every `orphan_sweep_interval` |
| Docs | `deployment_procedures.md` §Data servers, `rig_runbook.md`, `mvp.env.example` | Commands, the stop, key gate override, check-in |

## Task Results

| What | Test |
|------|------|
| Site check-in message | 21 `the_main_check_in_adds_up_the_alarms_of_every_data_server` |
| Stages-only sweep | 04 `a_stages_only_sweep_removes_an_old_staging_file_and_keeps_an_old_rowless_blob` |

## Checks

`rust-lint.sh` OK; `check-db-gates.sh` 6/6; `cargo test -p sunnycloud-data-server -p sunnycloud-server -p sc_config -p sunnycloud-blobstore`: 108 suites, all pass.

The data server's compose and install belong to AZ-4517.
