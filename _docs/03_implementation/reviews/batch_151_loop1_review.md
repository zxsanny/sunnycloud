# Code Review Report

**Batch**: 151 (AZ-4023, AZ-3947, AZ-3948) | **Date**: 2026-11-30 | **Verdict**: FAIL (3 High, 2 Medium, 4 Low); one fix round, then PASS_WITH_WARNINGS

Full mode, all seven phases, one read-only pass by an independent agent; findings checked by the parent against the
code. No `_docs/02_document/REVIEW.md`: the skill is the policy.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| F1 | High | Bug | `tests/compose.test.yml:257` | `SSL_CERT_FILE` named a file that did not exist at api start (and replaced the system store): the api could not start | Fixed by the parent: `SSL_CERT_DIR=/etc/ssl/certs:/caddy-root`, Caddy's root exported by `tests/run.sh` into a world-readable `e2e-results/certs` made before `up`; the operator CLI and core suites pass on the stack |
| F2 | High | Spec-Gap | AZ-4023 Blackbox Tests | No stack cases for AC-2..AC-5 | Fixed: `tests/consumer/suites/doctor/` (7 cases), six `doctor-*` api variants, the fault proxy `tests/compose.doctor.yml`; all PASS on the stack |
| F3 | High | Spec-Gap | `render-hostile.spec.ts:322-330` | AZ-3947 AC-2 MP4 control skipped although MP4 fixtures exist | Fixed: `tests/run.sh` makes the media set for every profile; the case PASSES in Chromium, Firefox, WebKit |
| F4 | Medium | Maintainability | `src/server/src/root/lists.rs:100` | Probe timeout a constant | Fixed: config key `doctor_probe_timeout` (10 s, 1-60 s) |
| F5 | Medium | Bug | `lists.rs:104, :188` | A TLS client build failure aborted the whole doctor list | Fixed: `ProbeTls` keeps the error; a `public_url` Fail names the trust store; proving tests. The same pattern in 01's providers check: backlog `identity-providers-check-without-ca` |
| F6 | Low | Maintainability | `_docs/04_deploy/mvp_runbook.md:52-57` | MVP's expected doctor result not updated | Fixed (runbook note); MVP env change: backlog `mvp-doctor-public-url-and-proxy` |
| F7 | Low | Maintainability | AZ-4023 spec :136 | Status "Open for the stack" out of date | Fixed |
| F8 | Low | Maintainability | `test_edge_listeners.py:6` | Docstring says the stack sets no trusted proxies | Fixed |
| F9 | Low | Spec-Gap | AZ-3947 Scope | Open action is `<a download>`, not `TransferService.download` | Owner question (batch report, Discovered) |

## Checked and fine

- No `unwrap()`/`expect()` in production doctor code; typed errors; bounded timeouts (one around resolution, TCP and
  handshake, one around the probe).
- The probe sends no credential and creates no state (401 before the body limit; three runs against the real server
  change nothing; the stack case counts rows and uploads).
- No secret in findings (only the parsed authority; user info refused and never echoed).
- Dependencies match sync-core's; the lock gained one edge.
- AZ-3948: the flag is read only at build time; the release image builds the v1.0 bundle; off and on builds checked.
- AZ-3947: decided by the server's media type; DOM observer, sentinels, CSP and page-error checks.
