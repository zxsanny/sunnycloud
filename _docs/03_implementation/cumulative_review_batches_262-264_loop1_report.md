# Cumulative Code Review

**Batches**: 262-264 (AZ-4521 parts 3-5: the role and its loop, the commands and settings, check-in on every machine and stale stages) | **Date**: 2026-12-18 | **Verdict**: PASS after one fix (in batch 265)

## Findings

| # | Severity | Where | Finding | Outcome |
|---|----------|-------|---------|---------|
| 1 | High (Bug) | `21/src/config.rs` `replica_url` | `postgres://sunnycloud@/sunnycloud?host=…` does not parse in sqlx (an empty host): `data-server run` would refuse to build | Fixed in batch 265 (`@localhost` plus `host=`, unit test); found by the component test |

## Checked across the batches

- **One owner per step**: the loop (262) runs every step in one sequence, so a removal step never runs beside a copy step (the owners-file race of the 167-170 review); an operator command in a second process waits on the book's lock (263).
- **Main server unchanged without data servers (AC-2)**: no new janitor without `check_in_url` (264), no new required key (every `data_server_*` key is bound only by `data-server ...`), the health item reads Ok with no data server (260).
- **Production composition is what runs**: `data-server run` builds through `DataServerMachine`; the component test (265) uses the same composition, giving only the PostgreSQL-program parts.
- **No secret in logs**: `check_in_url` is a secret key and never logged; the replica URL carries no password (socket, trust hba).

## Left

The real-host checks (AC-1, the AC-4 and AC-5 timing run) wait on D10's root work; the installer is AZ-4517.
