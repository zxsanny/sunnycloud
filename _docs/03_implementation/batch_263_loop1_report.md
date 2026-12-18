# Batch Report

**Batch**: 263
**Tasks**: AZ-4521_pipeline_second_data_server (part 4: the data server commands and settings)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 259-261

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Settings | `shared/config/src/table.rs`, `21/src/config.rs` | 13 `data_server_*` keys; `DataServerConfig` with the folder layout under `data_server_root`, the replica URL over the standby socket, copy, removal and role settings |
| Composition | `server/src/root/data_server_role.rs` | `DataServerMachine`: credentials, link and keyring with its key folder; `role(id)` builds every part with no connection |
| Commands | `server/src/commands/data_server.rs`, `data_server_commands.rs`, `dispatch.rs` | `data-server run|release-freeze|keep-files`; `admin data-servers`, `admin key-gate-override --key-id` |
| Config checks | `server/src/command_config.rs` | `KeyGroup::DataServer` and `KeyGroup::BlobVolume` (04 without the master key); the `admin` data server commands bind the server table |
| Removal book lock | `21/src/removal/book.rs`, `keeper.rs` | An operator command in a second process and the run loop's removal step never overlap (`flock` from `rustix`; MSRV stays 1.88) |

## Checks

`rust-lint.sh` OK; `check-db-gates.sh` 6/6; `check-pinning.sh` 0 unpinned; `cargo test -p sunnycloud-data-server -p sunnycloud-server -p sc_config` all pass.

## Left for batch 264

The main-server check-in, the stale-stage sweep, the compose service and the operations docs; then the component test (AC-4 to AC-8).
