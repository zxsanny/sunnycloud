# Batch 146, loop 1: AZ-4021, AZ-4405

**Batch**: 146
**Tasks**: AZ-4021_release_caddyfile_security_headers, AZ-4405_remediate_worker_log_fields
**Date**: 2026-11-29
**Tracker**: AZ-4021, AZ-4405 → In Testing after the commit (read back)
**Last cumulative review**: batches 143-145 (the next is due after batch 148)

Two parallel workers with disjoint owned paths (edge: `deploy/`, `tests/`; worker: `src/worker`, `src/shared/observability`).
AZ-4021 became ready when the operator postponed N1 (its dependency on the S1 spike AZ-3799 was dropped). One review fix
round each (the edge worker for all ten findings; the parent for the five Low worker findings).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4021 | Done | `deploy/tests/check-caddyfile.sh` 73 checks; core stack: edge suite and self-tests PASS 92, FAIL 0; `share_links`, `sign_in`, `http_api` 36/36 | NOT-RUN(NO-SERVICE): AC-1 SPA half until the API serves the bundle (AZ-3935), AC-3 until a browser harness (AZ-3950), the in-suite AC-5 disk case (backlog `e2e-proxy-inspection`; measured from the host: 0 B growth) |
| AZ-4405 | Done | `sunnycloud-worker` + `sc_observability` 262, worker `test-clock` 227, `decoder-runner` host tests (one timing case passed alone) | none |

## What was built

- **AZ-4021**: the release `deploy/compose/Caddyfile`, used unchanged by the test stack (`PUBLIC_HOST`, `TLS_ISSUER`
  `acme` by default, `internal` in the test stack): admin off, TLS 1.3, h1/h2, port 80 redirect, body limit 64 GiB, no
  buffering; `/api` and `/api/v1/realtime` matched on the raw URI exactly as the API's `mount.rs` does (case, `%XX` and
  `//` cannot route an SPA answer around the policy), realtime over HTTP/1.1, everything else over h2c with the 16 §5 CSP
  replacing any upstream value; 60 s response-header timeouts; `X-Forwarded-For` replaced. The policy gains
  `object-src 'none'` (16 §5 changed first). Test-stack healthcheck: the port-80 redirect plus a TLS handshake for
  `PUBLIC_HOST`. Unit check `deploy/tests/check-caddyfile.sh` (validate and adapt in the pinned image read from the test
  compose file; the API's `/api` rule against 22 sample URIs); consumer suite `tests/consumer/suites/edge/` with a small
  standard-library HTTP/2 client.
- **AZ-4405**: each slot job runs inside `sc_observability::slot_job_span(job_id, kind, attempt, slot)`; the heartbeat
  inherits it; `job failed` carries `err_code`, `job finished` ends every job; every failure code goes through
  `Failure::new`, which checks the log-code shape in debug builds (`sc_observability::is_log_code`); contract 1.5.0.

## Code Review Verdict

`reviews/batch_146_loop1_review.md`: the edge pass was FAIL on one High (path normalisation mismatch with the API), the
worker pass PASS_WITH_WARNINGS; after one fix round PASS_WITH_WARNINGS.

## Test Suite

- CI-parity: `rust-lint.sh` all 9 steps PASS; whole workspace under llvm-cov nextest: 4,485 tests, 4,482 passed, 3 failed
  under load (`sunnycloud-sharing` `pt_06_1_functional_open_and_content_mix` below its request rate while sibling
  database tests took 97 s each; `sunnycloud-sync-feed` `fifty_concurrent_publishes…` and `fifty_concurrent_updates…`
  with `Unexpected(Unavailable)` from the shared dev database), all three PASS alone; coverage gate on that run's data
  88.62 % overall, all 16 critical paths at or above their floors; `check-pinning`, `check-licence`, `check-no-sql-now`,
  `check-db-gates`, `check-audit-sql`, `deploy/tests/check-caddyfile.sh` PASS; vault, test-clock and http-api
  test-clock legs PASS. After the fix rounds: worker and `sc_observability` tests, clippy and rustfmt on the changed
  files; `check-caddyfile.sh` and the core stack runs above.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The API does not serve the web bundle yet (`serve` does not call `with_spa`; `api.Dockerfile` has no web stage) | AZ-4021 AC-1, IT-16-9 | AZ-3935 (its scope); the edge case runs by itself then | clear |
| 2 | `mvp_roadmap.md` D2 said Caddy serving the SPA was "the design in containerization.md"; the release design has the API serve it | D2 | D2 reworded (MVP only) | clear |
| 3 | The live MVP edge lacks the raw-URI matchers, `object-src` and the realtime timeout | — | Backlog `mvp-caddyfile-follows-release-hardening` (needs the operator's OK to reload) | clear |
| 4 | No CI job runs `deploy/tests/*.sh` | — | Backlog `ci-runs-deploy-tests` | clear |
| 5 | e2e-ctl cannot read the proxy; byte counters need an access log | environment.md:200 | Backlog `e2e-proxy-inspection` | clear |
| 6 | The test stack trusts no proxy (one client address for all) | — | Backlog `test-stack-trusted-proxies` | clear |
| 7 | The CSP string is in five places | — | Backlog `csp-policy-one-source` | clear |
| 8 | The 5 GiB edge case runs on every core run (3.2 min) | environment.md:334 | Backlog `core-stack-large-cases-tier` | clear |
| 9 | A new file in `deploy/compose` came out 0660 (checkout default ACL); caddy could not read it | — | Gotcha `checkout-default-acl-hides-files-from-other-uids.md` extended | clear |
| 10 | Shared host: containerd snapshot error once, Docker address pools full (25 stacks of another project) | — | Existing gotchas; waited, no prune | clear |

## Commit

`[AZ-4021] [AZ-4405] Release Caddyfile and edge checks; worker log fields`. Body: one line + `Loop: 1`.

## Next

Batch 147: AZ-3935 (SPA scaffold: the API serves the bundle, the web build stage), then AZ-3956 and AZ-3950. AZ-4403
waits for D15.
