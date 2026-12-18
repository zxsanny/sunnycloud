# Batch Report

**Batch**: 253
**Tasks**: AZ-4518_database_replication_and_lag_alarm (part D1: the data server's end of the tunnel and the lag watch)
**Date**: 2026-12-18
**Tracker**: stays In Progress (part D2, the standby itself, waits on the owner's choice of where it runs)
**Last cumulative review**: batches 250-252

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Tunnel client | `src/components/21_data_server/src/tunnel_client.rs` (`ReplicationTunnelClient`) | Local listener for the standby; each connection becomes one WebSocket (`wss`, rustls with ring and the platform trust store, as 01's outbound client) to the main server's tunnel route with the data server's token, the previous token tried when the current one is refused. No state, no reconnect (the standby reconnects, AC-5). Plain `ws` only to a loopback host. A connection-level accept failure keeps the listener; repeated failures to open log at info after the first warning |
| Lag watch | `src/components/21_data_server/src/standby/lag.rs` (`LagWatch`, `StandbySample`, `LagState`) | AC-2 from log positions and this machine's clock only: caught up when streaming, contact within the limit and replay at the main server's reported log end; the alarm once behind for more than the limit, with the last caught-up time; clears when caught up. Implements `ReplicaLag` (unknown or a stale sample counts as behind) |
| Dependencies | `src/components/21_data_server/Cargo.toml` | futures-util, rustls, rustls-platform-verifier, tokio-rustls, tokio-tungstenite: all already in the lockfile (five new edges, no new package) |

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4518 | D1 done. D2: the standby (base copy with a fast checkpoint, rebuild past the cap, reading it for the lag watch) | Six lag unit tests (the spec's AC-2 table: idle source, slow copy, no contact, recovery, clocks that differ, plus a start and a stopped sampler) | The tunnel client is proved end to end with the standby in D2 (no infrastructure test, owner's direction) |

## Checks

- `scripts/ci/rust-lint.sh`: OK. `cargo test -p sunnycloud-data-server`: all pass. Pinning: OK.

## Review

`reviews/batch_253_loop1_review.md`: three findings, all fixed.
