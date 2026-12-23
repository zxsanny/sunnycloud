# Batch Report

**Batch**: 278
**Tasks**: AZ-4722_google_drive_connection (01 part: `IdentityDriveConnections`)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4722_google_drive_connection | Partial (routes and wiring in batch 279) | 24 files | 11/11 new pass; identity suite 54/54 targets pass | 2 Low |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_278_loop10_review.md](reviews/batch_278_loop10_review.md): two Low findings, none auto-fixed (both
named as accepted there).

## Test Suite

- `cargo test -p sunnycloud-identity`: 54 test targets, all pass (real PostgreSQL 18), among them the 10 tests of
  `tests/google_drive.rs` and the new config case.
- `cargo test -p sunnycloud-server --test command_config`: 14 passed (the identity key group lists the two keys).

CI-parity: PARTIAL (macOS). Run: `cargo fmt --all --check` PASS; `cargo clippy -p sunnycloud-identity --all-targets
-- -D warnings -A clippy::unnecessary_fallible_conversions` PASS; `scripts/ci/check-migrations.sh` PASS (29 pairs
applied, reverted, re-applied); `check-no-sql-now.sh`, `check-db-gates.sh`, `check-audit-sql.sh`, `check-licence.sh`,
`check-pinning.sh` PASS. Not run: `audit.sh` (`Cargo.lock` gains one edge, sunnycloud-identity to zeroize, no new
package; cargo-deny and cargo-audit install on Linux only), the sqlx offline data check (no `query!` macro changed),
coverage and the Linux-only clippy legs. `dev` is not pushed until those are green on Linux.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Only one of the two client files is set | AZ-4722 config | The start is refused naming the missing file, as for a half-configured sign-in provider | clear (same rule as the providers, `config.rs` `check_providers`) |
| 2 | The person unticks the Drive permission on Google's consent screen (granular consent), or declines | AZ-4722 outcome | The callback is refused and nothing is stored; the page shows the error | clear (read-only Drive is the import's only scope) |
| 3 | Google rotates the refresh token on a refresh | AZ-4722 AC-2 | The new token is sealed and replaces the old one, guarded by the old bytes | clear |
| 4 | A connection made again replaces the earlier one; the earlier token is not revoked | AZ-4722 outcome | Revoking at Google ends the whole grant of the app, so it would also end the new token | clear |
| 5 | A master key that no longer opens the sealed token (retired, or the ring not loaded) | AZ-4722 AC-2 | `access_token` answers `ReconnectNeeded` without marking the row; 04 logs the refusal | clear: safe to accept unread (a new connection seals under the current key) |
| 6 | An access token lasts about an hour, and the job may run longer | AZ-4723 | The job asks `DriveAccess` at its start and again after Google answers 401; no expiry crosses the port | clear (carried to AZ-4723) |
| 7 | Connecting and disconnecting write no audit event, and an account purge deletes the row without revoking at Google | none | Not in AZ-4722's ACs; proposed as a backlog task at loop close | unclear (a product decision; no AC changes in this loop) |

## Commit

`[AZ-4722] Identity: connect Google Drive, seal and refresh its token`. Body: one line + `Loop: 10`.

## Next Batch: 279 (AZ-4722 in 11 and 12: the routes, `feature_off`, the wiring)
