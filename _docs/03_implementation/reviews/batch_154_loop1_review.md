# Code Review Report

**Batch**: 154 (AZ-4422, AZ-4423, AZ-4424, AZ-4425) | **Date**: 2026-12-01 | **Verdict**: PASS_WITH_WARNINGS (0 Critical, 0 High, 2 Medium, 8 Low)

Full mode, all seven phases, one read-only pass by an independent agent; findings checked by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| R1 | Medium | Spec-Gap | `src/server/tests/server_info_version.rs` | The image `VERSION` path was only reasoned about (a re-implemented `resolve`, a Dockerfile text check) | Fixed: consumer test `suites/http_api/test_server_info_version.py` reads the served `version` of the test stack's image, built with `VERSION: e2e`; the docker image build itself stays unverified here |
| R2 | Low | Maintainability | `server_info_version.rs:47-52` | The Dockerfile check finds the stage by text | Kept: a reformat fails the test loudly, no silent pass |
| R3 | Medium | Security / Docs | `contracts/11_http_api/server_info.md:60` | The note "reveals nothing beyond the sign-in page" was false with `version` | Fixed: the note names `version` and why the disclosure is accepted |
| R4 | Low | Spec-Gap | `_docs/04_deploy/acceptance.md:46` | Named the `shared/config` rule removed in AZ-4419 | Fixed |
| R5 | Low | Maintainability | `src/worker/src/settings.rs:30-56` | The worker's ceiling check is a second enforcement of the table ranges (production binds them in `sc_config`, other environments do not) | Kept: same precedent as 01 identity's ceilings; numbers have one owner (the table). Backlog `config-bind-ceilings-in-every-environment` |
| R6 | Low | Bug | `watchdog.rs:28-36` | `deadline()` could fall back to "now" | Fixed: `from.checked_add(after).unwrap_or_else(\|\| from + FAR)` |
| R7 | Low | Maintainability | `watchdog.rs` tests | The deadline test does not pin `FAR` | Kept: the integration test with `Duration::MAX` is the regression pin |
| R8 | Low | Spec-Gap | `shared/config/tests/ranges.rs:42-55` | A copy of the table literal | Kept: a change-detector on purpose |
| R9 | Low | Scope | `01_helper_config.md` | The helper table had no ranges for the four timers | Fixed |
| R10 | Low | Maintainability | OpenAPI snapshot | Snapshot is one minified line | Checked by the drift gate in CI-parity |

## Checked and fine

- Dockerfile: `ARG VERSION` after the cook layer and the source copy, set on the `RUN` only (never `ENV`: the runtime refuses an unknown `SUNNYCLOUD_*` variable).
- All `ServerInfo` and `IdentityConfig` constructors updated; the sync-core DTO ignores unknown fields.
- No stack sets `allow_plain_http_dev` with `environment=production`; the refusal text names the key and no value.
- No unwrap/expect in production code, no silent suppression, files under 500 lines.
