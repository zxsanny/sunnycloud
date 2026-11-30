# Batch 151, loop 1: AZ-3947, AZ-3948, AZ-4023

**Batch**: 151
**Tasks**: AZ-3947_render_mode_hostile_content, AZ-3948_vault_placeholder, AZ-4023_http_doctor_checks
**Date**: 2026-11-30
**Tracker**: AZ-3947, AZ-3948, AZ-4023 → In Testing after the commit (read back)
**Last cumulative review**: batches 146-148 (149-151 is due now)

Three parallel workers; the Rust worker built and tested in its own target folder (`src/target/w151-doctor`), so it
shared no build folder. Each task started with a gap analysis (Status section of each spec).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-3947 | Done | `NameLink.test.ts`; browser `render-hostile.spec.ts` (hostile set, controls including the MP4, panel and notices) in Chromium, Firefox, WebKit; `render-storage.spec.ts` (sentinels, storage blocked) | Open action for `attachment`: owner question (Discovered #1) |
| AZ-3948 | Done | `tests/vault.test.ts` (real v1.0 and flag-on builds into temp folders, a seeded vault import that must fail), `routes.test.ts`; browser `vault.spec.ts` | `VaultPageV12.svelte` is a stand-in until E-26/n01 |
| AZ-4023 | Done | lib 10 and it 8 doctor tests (TLS 1.3/h2, TLS 1.2, HTTP/1.1, 413 fixtures, no state, no secret); stack suite `tests/consumer/suites/doctor/` 7 cases PASS; operator CLI AT-12-1 and ST-12-3 PASS | 1.5 GB whole-browser bound unrelated; none |

## What was built

- **AZ-3947**: tests only; the render rule, open action and share page already followed the spec.
- **AZ-3948**: build flag `SUNNYCLOUD_WEB_VAULT` (unset or 0 the placeholder, 1 the v1.2 page, any other value stops
  the build) choosing the module behind the `$vault-page` alias, so a v1.0 bundle never contains vault code.
- **AZ-4023**: `doctor` checks `public_url` (https origin, resolution, TLS 1.3, ALPN h2; a missing CA is a Fail naming
  the trust store) and `proxy` (empty trusted-proxy list Warn; a 3 MiB unauthenticated probe per D19, a proxy 413 Fail);
  config key `doctor_probe_timeout` (10 s); contract `http_server.md` 1.6.0; dependencies as sync-core's.
- **Parent, test stack**: `proxy` network fixed at 172.29.11.0/24 (dynamic from .128/25), Caddy 172.29.11.2 with the
  `sunnycloud.test` alias, `SUNNYCLOUD_TRUSTED_PROXIES=172.29.11.2/32`, the api's `SSL_CERT_DIR` with Caddy's exported
  root (`tests/run.sh` makes `e2e-results/certs` world-readable before `up`); the media set for every profile; the
  fault proxy `tests/compose.doctor.yml` (worker); docs `environment.md`, `tests/README.md`, MVP runbook note.

## Code Review Verdict

`reviews/batch_151_loop1_review.md`: FAIL (3 High, 2 Medium, 4 Low); one fix round, then PASS_WITH_WARNINGS (F9 is
an owner question).

## Decisions

| id | question | outcome |
|----|----------|---------|
| D19 | Route and form of the 3 MiB proxy probe | applied, safe to accept unread (`_docs/02_task_plans/az-4023-doctor/decisions.md`) |

## Test Suite

- Web unit: 79 files, 1,017 PASS (before the review round; `vault.test.ts` 11/11 after it); svelte-check, eslint clean;
  prettier clean outside the stray `src/web/src/target/` cache.
- Stack, core profile: operator CLI 8 PASS, 2 NOT-RUN(HW-REF); the rest (incl. the new doctor suite) 164 PASS,
  76 skipped, 0 FAIL. Web profile: 157 PASS, 2 NOT-RUN (FT-P-79 step 3, backlog `version-gate-update-url-config`),
  0 FAIL.
- CI-parity: `rust-lint.sh` 9/9 PASS; `test_hold` PASS; quick checks `check-pinning`, `check-licence`,
  `check-no-sql-now`, `check-db-gates` PASS; web build into a scratch folder PASS (`src/web/dist` untouched), generated
  client unchanged. Not green, outside this batch: `check-audit-sql.sh` and its script test, and `migrate_interrupted`
  in the vault and test-clock legs, both from commit `d073345` (batch 149 report). Coverage run: 4,519 tests, 4,517 PASS,
  2 FAIL that PASS alone twice each (`admin_acceptance::at_07_1…purger_restart`, `tree::publish_concurrency::fifty…`,
  load), so the 75 %/90 % gate was not computed.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The open action for an `attachment` file is a plain `<a download>`, not `TransferService.download` (which would open Chromium's save dialog on every click; the row menu's Download is the checked path) | AZ-3947 Scope | Keep; amend the scope line (owner) | unclear (owner) |
| 2 | 01's providers check aborts `doctor` with no CA, as AZ-4023's did | — | Backlog `identity-providers-check-without-ca` | clear |
| 3 | Server tests resolve `cloud.example.org` through the new checks | — | Backlog `server-tests-no-real-dns-for-public-url` | clear |
| 4 | The MVP host shows a `proxy` Warn and a `public_url` Fail with the staging certificate | — | Runbook note; backlog `mvp-doctor-public-url-and-proxy` | clear |
| 5 | `VaultPageV12.svelte` stand-in until the v1.2 page (E-26/n01 keeps the `data-vault-page` marker) | AZ-3948 AC-3 | Keep | clear |

## Commit

`[AZ-3947] [AZ-3948] [AZ-4023] Hostile content, vault flag, doctor URL checks`. Body: one line + `Loop: 1`.

## Next

Cumulative review of batches 149-151; then the next dependency-ready tasks.
