# Security Audit Report — One shared pool of space (loop 13)

**Date**: 2026-12-21
**Scope**: the diff of AZ-4733: the optional installation default (config, 07a), the shared free space (04 `shared_space.rs`),
the pre-check of small uploads and the import room (03), the account and admin answers (07, 11), the wiring (12), the web
meter and Quotas tab, the deploy examples. Lite escalated on T1 (`deploy/**`, `.env.example`) and T3 (size), so this is
the full pass over the diff. The repository-wide audit of 2026-11-30 stays as it is in the other files of this folder.
**Verdict**: PASS_WITH_WARNINGS

## Summary

| Severity | Count |
|----------|-------|
| Critical | 0 |
| High     | 0 |
| Medium   | 1 (accepted) |
| Low      | 1 (accepted) |

## Dependencies

No manifest or lockfile changed. `bun audit --audit-level=high`: no vulnerabilities (302 packages).

## OWASP Top 10 Assessment

| Category | Status | Evidence |
|----------|--------|----------|
| Broken Access Control | PASS | no new route; `shared_free` is only in the caller's own quota view and the admin list, whose access rules are unchanged; null for anyone with an own limit, so self-registered people (5 GiB, `07a_quota/src/admin.rs:249`) never learn the disk's free space (D5; `tests/shared_space.rs`) |
| Cryptographic Failures | N/A | nothing touched |
| Injection | PASS | no SQL text changed by input; the probed path is the configured blob root, never a request value (`04_blobstore/src/shared_space.rs`) |
| Insecure Design | F1 Medium, F2 Low | below; a missing or unreadable volume is a failure, never "unlimited" (`tests/shared_space.rs`, third test) |
| Security Misconfiguration | PASS | the examples only drop a setting; every invited person is limited by the disk floor (`SUNNYCLOUD_BLOB_FREE_RESERVE`), which 04 enforces under one lock |
| Vulnerable Components | PASS | no change |
| Identification and Authentication Failures | N/A | nothing touched |
| Software and Data Integrity Failures | N/A | nothing touched |
| Security Logging and Monitoring Failures | PASS | no new log line; the free-space alarm of the server is unchanged |
| SSRF | N/A | no outbound call |

## Findings

| # | Severity | Category | Location | Title | Status |
|---|----------|----------|----------|-------|--------|
| F1 | Medium | Insecure Design (DoS) | `07a_quota/src/ledger.rs`, D1 | One person without a limit can fill the space of everybody | accepted: this is the model the owner asked for; the floor keeps the server itself working, and the admin can give a person a limit |
| F2 | Low | Insecure Design | `04_blobstore/src/writer`, D3 | With `blob_preallocate = false` a running upload does not hold its space | accepted: not the default; the floor is still checked |
