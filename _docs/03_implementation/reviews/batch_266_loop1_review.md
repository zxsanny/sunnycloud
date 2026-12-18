# Code Review: batch 266 (loop 1)

**Scope**: AZ-4517 part 1 | **Level**: medium | **Verdict**: PASS

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `21/src/role/ready.rs` | The first draft fetched the key bundle, which seals a new version and password on every call | Fixed: read-only readiness route |
| 2 | High (Test) | `pipeline_data_servers.rs` | One replication slot leaked per run (cluster-wide) | Fixed: revoke at the end; gotcha written |
| 3 | Low (Doc) | `11/src/services.rs` | Stale doc comment on `release` | Fixed |
