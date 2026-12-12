# Batch Report

**Batch**: 203
**Tasks**: AZ-3910_settings_release_gates
**Date**: 2026-12-12
**Tracker**: AZ-3910 In Testing with this commit
**Last cumulative review**: batches 198-200; 201-203 reviewed next

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3910_settings_release_gates | Done | `scripts/ci/desktop-check-settings-deps.sh`, `scripts/ci/desktop-build-settings.sh` (new), `ci.yml` (`supply-chain` step, nightly job `settings-release`), `scripts/ci/README.md`, `ipc_schema` doc comment | Seeded runs (not kept) | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 no HTTP client, no GPU renderer | Pass | Real tree: 346 crates on Linux, 260 on Windows, none forbidden. Seeded copies: `hyper` added, and Slint's `renderer-femtovg` on, each failed and named the crate on both systems |
| AC-2 size recorded | Pass (local) | `desktop-build-settings.sh`: `settings` profile, 2 min 18 s here, 14,613,768 bytes; size in the log, `size.txt` and, on CI, the job summary and the artifact. Runs nightly and on demand |
| AC-3 no token over IPC | Pass (schema), capture not run | No IPC type can hold a token; the capture against the real daemon is an integration test (owner's direction 2026-12-02) |
| AC-4 no secrets in logs | Pass (review), sentinel run not run | No log statement of the window carries a path, a user code or daemon data |
| AC-5 gate blocks | Pass | Both are workflow steps; a failure fails the run. No desktop release workflow exists yet |

The `ipc_schema` crate doc pointed at `tests/schema_walk.rs`, removed by AZ-4466; it now says no test walks the types.
