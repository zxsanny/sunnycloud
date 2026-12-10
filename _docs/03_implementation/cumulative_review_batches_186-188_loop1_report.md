# Cumulative review, batches 186-188 (loop 1)

**Date**: 2026-12-10
**Range**: after `6cb63b5` (batch 185) through the commit of batch 188
**Batches**: 186 (AZ-4003 Android test setup), 187 (AZ-3992 sign-in up to the browser), 188 (AZ-3993 photo source)
**Verdict**: PASS (three findings of the review, all fixed in batch 188)

## Findings, fixed

| Severity | Finding | Fix |
|---|---|---|
| High / Bug | With the real photo source, a change without an edit would have sent an uploaded photo again, so one moved or deleted on the server came back | The same content as before sends nothing (`mark_unchanged`) |
| Medium / Maintainability | The photo source logged exception texts, which can hold a file name | Only the kind of failure is logged |
| Medium / Bug | One photo row without a name would have failed every listing | The photo's id is its name then |

## Cross-batch checks

- **One canonical path.** One upload loop in Rust; Kotlin lists and opens photos only. One `Session` helper for the phone tests
  of batches 187 and 188, one app step per process.
- **Account change.** The checkpoint emptied for another account (187) also drops the remembered content of uploaded photos
  (188), so nothing counts as uploaded for the new account.
- **Contracts.** `backup_core.md` and `status_channel.md` match the code. `sync_api` got one document note (187). The server, the
  desktop and `ipc_schema` are unchanged.
- **Dependencies.** `rustls-platform-verifier` (Kotlin half, version read from the Rust lock file), the Appium packages of the test image. None in 188.
- **File length.** No touched file passes the cap of 500 lines; `asset_repo.rs` is at 476.

## Carried items

- No release before the warning about a user-added certificate (AZ-3996).
- The browser half of the sign-in: AZ-4612, waits for D31 and D32.
- Albums backed up by default: the owner's decision, flagged in AZ-3999.
- The emulator sometimes crashes while it loads a snapshot (gotcha `android-emulator-snapshots-and-backup-answers`).
