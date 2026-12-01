# Code Review Report

**Batch**: 153 (AZ-4419, AZ-4420, AZ-4421) | **Date**: 2026-12-01 | **Verdict**: PASS_WITH_WARNINGS (no Critical or High; 2 Medium, 3 Low)

Full mode, all seven phases, one read-only pass by an independent agent; findings checked by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| F1 | Medium | Spec-Gap | `deploy/tests/check-caddyfile.sh:122-131`, no consumer test | AZ-4420's "asset gzip, /api never" had structural checks only; nothing sent `Accept-Encoding` | Fixed: `tests/consumer/suites/edge/test_edge_compression.py` (script gzip + Vary + one policy + decoded body equal; wasm; index and SPA fallback; zstd; `/api` never compressed) |
| F2 | Medium | Spec-Gap | `containerization.md:132-147,206` | The public-host alias on Caddy is documentation only: no release compose file exists | Backlog `release-compose-file-public-alias`; the task closes on part 2 (compression) and the documented part 1, stated in its Status |
| F3 | Low | Spec-Gap | `src/server/tests/command_config.rs:327-388` | The plain-secret refusal was tested through `serve` only, the AC says `serve` and `doctor` | Fixed: `doctor_preflight::a_plain_secret_variable_is_a_configuration_finding_naming_the_file_form_and_never_its_value` |
| F4 | Low | Maintainability | `deploy/docker/api.Dockerfile:2` | Header said "no build args" | Fixed |
| F5 | Low | Style | `deploy/compose/Caddyfile:16` | A 152-character comment line | Fixed |

## Checked and fine

- The plain-secret refusal covers every secret row for every binary (`bind.rs:146`, before the reader filter); no valid install sets a plain secret (compose files, env examples, scripts, workflows, Dockerfiles, consumer suites, e2e-ctl fixtures); the value is never echoed.
- All six removed config tests have an equivalent (01's `config_public_url.rs`, `config_providers_loader.rs`); one gap found by the worker, a production-with-dev-flag `http://` URL, was never enforced for `serve`: backlog `production-refuses-plain-http-public-url`.
- No compression oracle on the web route (static bytes, redirect-only sign-in return, small 404 bodies); `/api` and the realtime route are separate handles without `encode`; no test depends on web-app body size.
- The web version resolver matches the server's `Semver::parse`; a non-release `VERSION` keeps `package.json`'s version; the Dockerfile ARG scoping and layer order are fine; verified on a real web-stage build (`VERSION=1.2.3` gives `web/1.2.3`; a mismatched `WEB_VERSION` fails the build).
- One check left to the CI runtime: `version.test.ts` spawns `process.execPath --eval` with an ESM import and top-level await (Node 22.7 or later; bun here).
