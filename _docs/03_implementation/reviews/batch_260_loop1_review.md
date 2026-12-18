# Code Review: batch 260 (loop 1)

**Scope**: AZ-4521 part 1 | **Level**: medium | **Verdict**: PASS after fixes

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `serve/start.rs` | The replication sweep that a failed revocation relies on ("at the API's start") was never called | Fixed: best-effort sweep after the rotation gate |
| 2 | Low (Maint) | `root/data_servers.rs` | A multi-host `db_api_url` gives an unusable tunnel address | Fixed: documented as unsupported |
