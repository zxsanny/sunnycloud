# Security Audit Report — writes under way per person

**Date**: 2026-12-18
**Scope**: the diff of AZ-4704 (`07271093..HEAD` without `_docs/`), answering lite triggers T2 and T3. The
repository-wide audit of 2026-11-30 and its findings stay as they are in the other files of this folder.
**Verdict**: PASS

## Summary

| Severity | Count |
|----------|-------|
| Critical | 0 |
| High     | 0 |
| Medium   | 0 |
| Low      | 0 |

## Dependencies

No manifest or lockfile changed. `cargo deny --locked --offline check advisories`: advisories ok (the accepted
RUSTSEC-2023-0071 `rsa` ignore stands until 2027-02-04, `dependency_scan.md`).

## Static analysis of the changed code

| Check | Result | Evidence |
|---|---|---|
| Authorization | pass | no new endpoint; the cap is mounted inside `protect` (`registry/mount.rs:67-74`), so auth runs first; a counted route without a caller answers 500 (`write_cap.rs::admit`), it never skips auth |
| Who is counted | pass | key is `principal.account_id` of the authenticated caller; share-link visitors, workers and data servers are not counted (`write_cap.rs::counts`, unit test) — one person cannot use up another person's places |
| Input limits | pass | the refusal comes before body limits and the handler: no body byte read, no DB connection taken (router test) |
| Memory | pass | one map entry per account with writes under way, removed at zero (`account_cap.rs` Drop, unit test); only authenticated callers create entries |
| Panics | pass | no `unwrap`; a poisoned lock is recovered (`PoisonError::into_inner`); the place is given back on drop (answer, error, client gone, unwind) |
| Error answers | pass | refusal is the typed `overloaded` problem with `Retry-After: 1`; no account id or count in the body |
| Logs | pass | no new log line |
| Config | pass | `max_writes_per_account` range 1–1000, 0 refused (`table.rs`, `HttpConfig::check`); it protects the pool only while below `db_pool_max`, documented in the key comment and `01_helper_config.md` |

## OWASP Top 10 (2025) for this diff

| Category | Status | Note |
|---|---|---|
| A01 Broken Access Control | PASS | auth order above |
| A02 Security Misconfiguration | PASS | default 16 below `db_pool_max` 50 |
| A03 Software Supply Chain | PASS | no dependency change |
| A04 Cryptographic Failures | N/A | no crypto touched |
| A05 Injection | N/A | no query, command or markup built |
| A06 Insecure Design | PASS | the change adds the missing per-person bound on writes waiting for the account lock |
| A07 Authentication Failures | N/A | auth unchanged |
| A08 Software or Data Integrity | N/A | no update or signature path |
| A09 Logging and Alerting | N/A | no log change |
| A10 Mishandling of Exceptional Conditions | PASS | every exit gives the place back; refusal is a typed answer |

## Infrastructure

No Dockerfile, compose, CI or deploy file changed.

## Recommendations

None for this diff. Requires no DAST beyond the router test, which drives the real auth and cap layers over HTTP.
