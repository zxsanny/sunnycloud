# Code Review Report
**Batch**: 251 (AZ-4518 part B) | **Date**: 2026-12-18 | **Verdict**: PASS_WITH_WARNINGS

## Findings

| # | Severity | Category | Location | Finding | Outcome |
|---|----------|----------|----------|---------|---------|
| 1 | High | Bug | `tunnel.rs` bridge | A send to a data server that stopped reading had no time limit, so the tunnel could not see the database end its side and could outlive a revoke by minutes (AC-9) | fixed: each send bounded at 5 s |
| 2 | Low | Bug | `deploy/postgres/pg_hba.conf` | PostgreSQL does not start when uid 999 cannot read the file; a checkout with a restrictive umask breaks the db | fixed: rig runbook's not-verified list names the mode check |

## Checked
- **Who opens it**: the data server class of the auth layer (token of an enrolled, non-revoked data server); unwired, the same 403 as every data server route.
- **Where it goes**: one address set by the composition root from the API's database URL, never from the request; the database admits replication only from the API's address, only for the data servers' logins, only over TLS.
- **What it reads**: nothing; TLS runs inside, end to end.
- **Resources**: 4 connections per login; 1 MiB frames from the data server; no per-tunnel state.
- **Simplicity**: no registry, no watch, no new setting (D25).
