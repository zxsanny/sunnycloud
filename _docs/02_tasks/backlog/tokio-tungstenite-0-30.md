---
kind: queue-item
order: 550
source: _docs/OPERATOR_TODO.md, D90
origin: operator
severity:
depends_on: []
status: blocked
blocked_on: an `axum` release that uses tokio-tungstenite 0.30 (checked 2026-12-29: the newest, 0.8.9, needs 0.29)
created: 2026-12-29
scanned: 2026-12-29
---
# tokio-tungstenite 0.30

## Problem
The data server's connection and the realtime tests use `tokio-tungstenite` 0.29.0. PR 10 fails in three jobs; the reason is not known. `axum` 0.8.9 may still bring 0.29, which would leave two versions in the server.

## Outcome
0.30.0 (2026-07-11) is on `dev`, or its refusal is written down with the reason (for example: wait for `axum`).

## Code sections
`src/components/11_http_api/Cargo.toml`, `src/components/21_data_server/`, `src/server/Cargo.toml`, `src/Cargo.lock`.

## Acceptance checks
1. One version of `tungstenite` in the lock file, or the reason for two.
2. Full Rust run, feature legs, lint, audit, licence and pinning checks pass; CI green.

## Needs
none

## Constraints
No change to what goes over the wire. Before taking it, look at the publishing date of every package the lock file changes.

## Checked 2026-12-29: not yet
`axum` 0.8.9 (2026-04-14, the newest) requires `tokio-tungstenite ^0.29`, so 0.30 would stand beside 0.29 in the server program. What 0.30
adds for a server, refusing clients with a malformed `Sec-WebSocket-Key`, would not reach the connections that `axum` accepts. The three
failed jobs of PR 10 name other tests (`config::the_section_takes_the_table_defaults`, `pipeline_gc_retention`), not WebSockets.
