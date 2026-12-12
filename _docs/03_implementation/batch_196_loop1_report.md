# Batch Report

**Batch**: 196
**Tasks**: AZ-3672_pipeline_android_sign_in
**Date**: 2026-12-12
**Tracker**: AZ-3672 In Testing with this commit
**Last cumulative review**: batches 192-194; 195-197 reviewed next

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3672_pipeline_android_sign_in | Done; most of it was already proved by earlier tasks | `src/mobile_backup/tests`, `scripts/ci`, `.github/workflows/ci.yml` | 1 Rust test, 1 source check | None |

The task is the end-to-end check of the phone's sign-in. Following the owner's testing direction (2026-12-02: only our own
core logic, no new integration-layer tests), the gaps were closed in the core and in a source check, not with new phone tests.

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 sign-in, tokens only in the vault | Pass | Phone: `test_sign_in.py` (the browser signs the app in against the real server and mock-idp), `test_session.py` (no token in files, logs or backups). Channel: `NoTokenCrossingTest.kt` (sentinel scan of every payload), `no_token_schema_test.dart` |
| AC-2 one renewal, stored before use | Pass | New: `session.rs` `a_run_and_a_refresh_at_the_same_moment_share_one_client_and_so_one_token_renewal` (the worker's run and the app's call make one client; without the `connecting` lock it fails). sync-core `token_refresh.rs`: four parallel 401s make one refresh, and `on_rotated` stores before the new token is used. Phone: `test_session.py`, a kill between the refresh and the store keeps the family |
| AC-3 revoked family stops the backup | Pass | `session.rs` `a_session_refused_during_a_run_signs_the_phone_out` and `a_refused_refresh_signs_the_phone_out` (store cleared); phone `test_session.py` (a refused renewal leaves no tokens); `BackupWork.kt` stops the schedule on `TokenRejected`, the screen says "Sign in again". A revocation from the web's device list is not driven: the server has no such endpoint yet; the family is revoked the way the server does it, by a replayed refresh token |
| AC-4 address and trust | Pass | `test_app.py` (release build refuses http before any packet), `test_trust.py` (user-added CA accepted with the warning, also after a kill) |
| AC-5 every step has a caller | Pass | New `scripts/ci/mobile-check-sign-in-callers.sh` (renamed `mobile-check-callers.sh` in batch 197), a step of the CI job `mobile`; a seeded break (`exchangeCode` renamed) made it fail. `BackupCore::refresh` has no production caller and needs none (spec updated) |

## Test Suite

`mobile_backup` 122 tests pass; Rust lint (clippy, fmt, SQL offline data) passes; the new source check passes. No phone run:
nothing on the phone changed.

Review: the change is one test and one source check; read once, no findings.
