# Batch Report

**Batch**: 276
**Tasks**: AZ-4722_google_drive_connection (contracts part)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4722_google_drive_connection | Partial (ports only; batches 277-279 implement them) | 7 files | 3/3 pass | None |

## Code Review Verdict: PASS

[reviews/batch_276_loop10_review.md](reviews/batch_276_loop10_review.md): one Low architecture finding, fixed in the batch
(one commit per provider part).

## Test Suite

- Total: 3 tests (`contracts` tests `google_drive`, `blob_errors`)
- Passed: 3
- Failed: 0
- Skipped: 0

CI-parity: PARTIAL (macOS). Run: `cargo fmt --all --check` PASS; `cargo clippy --workspace --all-targets --locked
--keep-going -- -D warnings -A clippy::unnecessary_fallible_conversions`: every error in the macOS-only targets of gotcha
`workspace-clippy-on-macos.md`, none in this change; `check-pinning.sh`, `check-licence.sh`, `check-no-sql-now.sh`,
`check-db-gates.sh`, `check-audit-sql.sh` PASS. Not runnable on macOS: `rust-lint.sh` as a whole, `check-coverage.sh`,
the server feature legs. `dev` is not pushed until those are green on Linux.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The spec gives AZ-4722 no contracts task, though 11 reaches 01 and 01 reaches 04 only through `contracts` (module-layout rules 4 and 6) | AZ-4722 scope | Ports in their own batch, one commit per provider part, before any implementation | clear (module-layout.md rule 6) |
| 2 | Composition in 12 (`server/src/root`) is not in the spec's file list, but the new service and the sealer are built and injected only there | AZ-4722 scope | Batch 279 wires both in 12 and adds the field to `ApiServices` and its test sites | clear (module-layout.md rule 4: 12 is the composition root) |
| 3 | "Disconnect stops the person's job" needs the job to see the disconnect | AZ-4722 outcome, AZ-4723 | `DriveAccess::access_token` answers `NotConnected` once the row is gone; AZ-4723's job asks for a token before each Google call and stops on it | clear (AZ-4723 depends on AZ-4722) |
| 4 | Retiring a master key: `rewrap_batch` rewraps `blobs` only, so a refresh token sealed under the retired key no longer opens | AZ-4722 AC-2 | `access_token` answers `ReconnectNeeded` (and marks the connection), the person connects again; recorded as a risk in the plan | clear: safe to accept unread (undone by a new connection, no data lost) |

## Commit

`[AZ-4722] Contracts: SecretSealer port for small secrets at rest`, then
`[AZ-4722] Contracts: Google Drive connection and access-token ports`. Body: one line + `Loop: 10`.

## Next Batch: 277 (AZ-4722 in 04: `SecretSealer` for `MasterKeyring`)
