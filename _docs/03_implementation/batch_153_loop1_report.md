# Batch 153, loop 1: AZ-4419, AZ-4420, AZ-4421

**Batch**: 153
**Tasks**: AZ-4419_config_refuse_plain_secret_variable, AZ-4420_release_caddy_public_url_and_compression, AZ-4421_web_client_version_from_release
**Date**: 2026-12-01
**Tracker**: AZ-4419, AZ-4420, AZ-4421 → In Testing after the commit (read back)
**Last cumulative review**: batches 149-151 (the next is due after batch 154)

Backlog items taken as tasks (every dependency-ready todo task still needs hardware this host does not have: OPERATOR_TODO
N4, N5). Three parallel workers with exclusive file lists; each Rust worker built in its own target folder (deleted).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4419 | Done | `shared/config` secrets and rules tests, 01 identity `config_public_url`/`config_providers_loader`, server `command_config`, `config_binary`, `serve_start`, `doctor_preflight` (1 new, parent), worker `config`; each fails on the old code | none |
| AZ-4420 | Done | `deploy/tests/check-caddyfile.sh` (4 new pins) PASS; edge suite `test_edge_compression.py` 5 new, PASS through Caddy | the first run of 2 of them failed on the tests, not on Caddy (below) |
| AZ-4421 | Done | `version.test.ts` (new); web-stage Docker build: `VERSION=1.2.3` makes the bundle send `web/1.2.3`; a mismatched `WEB_VERSION=1.2.2` fails the build | none |

## What was built

- **AZ-4419**: a secret given as a plain `SUNNYCLOUD_<SECRET>` variable is a refusal (`Reason::SecretInVariable`) that
  names the file form (`SUNNYCLOUD_<KEY>_FILE`) and never prints the value; it holds for `serve`, every command that
  binds keys, and `doctor` (a configuration finding). One owner for the partly-configured-provider rule (batch 152 F3).
  Docs: helper config, blobstore, media jobs.
- **AZ-4420**: release Caddyfile: `encode zstd gzip` in the web app's `handle` only, so `/api` answers are never
  compressed (no compression oracle); the policy header and `Vary` stay; deploy docs updated.
- **AZ-4421**: the web bundle's client version comes from the release (`src/web/scripts/version.mjs`, Vite define,
  Dockerfile `ARG VERSION` / `ARG WEB_VERSION`); a mismatch fails the build.
- **Parent**: edge test `test_edge_compression.py`; `doctor_preflight` plain-secret test.

## Code Review Verdict

`reviews/batch_153_loop1_review.md`: PASS_WITH_WARNINGS; F1-F5 addressed (the edge compression test, the doctor
test, the Dockerfile header, the Caddyfile comment).

## Decisions

None. Deploy part 1 of AZ-4420 (public URL resolving to Caddy on the release host) is documented only; it needs the
release host.

## Test Suite

- Web unit: 1,059 PASS. Browser, profile `web`: 159 PASS, 0 FAIL.
- Core profile: 175 PASS, 78 skipped (hardware or tier), 2 FAIL in the new `test_edge_compression.py`:
  the wasm module is named in the transfer worker script, not in the main script (the test looked only in the main
  one), and the index is 457 bytes, under Caddy's 512-byte minimum for `encode`, so it goes out identity (correct).
  Both tests fixed; `suites/edge` rerun: 30 PASS, 2 skipped, 0 FAIL.
- CI-parity: `rust-lint.sh` PASS; `test_hold` PASS; `check-caddyfile.sh` PASS. Vault and test-clock legs: only
  `migrate_interrupted::migrate_killed_while_a_migration_waits…` fails (commit `d073345`, outside this batch).
  Not green, outside this batch: `check-audit-sql.sh`, same commit.
- Coverage run: 4,550 tests, 4,550 PASS, 129 skipped; the 75 % / 90 % gate passed (`check-coverage` OK).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | `/api/v1/server-info` reports a version not taken from the release | AZ-4421 | Backlog `server-info-version-from-release` | clear |
| 2 | Production accepts a plain `http` public URL | AZ-4420 | Backlog `production-refuses-plain-http-public-url` | clear |
| 3 | The release compose file needs a public alias | AZ-4420 | Backlog `release-compose-file-public-alias` | clear |

## Commit

`[AZ-4419] [AZ-4420] [AZ-4421] Plain secret variable refusal, release compression, web version from release`. Body: `Loop: 1`.

## Next

Batch 154, then the cumulative review of batches 152-154.
