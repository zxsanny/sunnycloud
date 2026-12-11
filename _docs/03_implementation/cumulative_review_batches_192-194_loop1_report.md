# Cumulative review, batches 192-194 (loop 1)

**Date**: 2026-12-11
**Range**: after `8ef1c85` (batch 191) through `e2be468` (batch 194)
**Batches**: 192 (AZ-4612 the phone app signs in through the phone's browser), 193 (AZ-3999 the phone app's screens),
194 (AZ-3996 the warning for a server trusted through a certificate the user added)
**How**: one independent read of the whole diff without tests and generated code, each finding checked against the code
**Verdict**: PASS after fixes (three findings, all fixed in the commit of this report)

## Findings, fixed

| Severity | Finding | Fix |
|---|---|---|
| Medium / Bug | A run that got no connection wrote `last_error` but kept the pause and storage of the run before: an "Update needed" card showed "server unreachable" as the server's text, a "storage full" card stayed up while the real cause was the connection | Such a run clears what the run before left (`begin_run`) before it stores the error (`backup_core.rs`, `not_connected`) |
| Medium / Bug | After a sign-in to another account the status showed the account before (name, counts, last backup) until a run connected, which a Wi-Fi-only setting can hold back | `exchange_code` connects once after the session is stored, so `bind_account` empties the checkpoint for the new account at once |
| Low / Bug | When writing the trust failed after the code exchange, the new server session was never stored and so never revoked | The trust is written after the session is stored, as best effort with the connection above; the sign-in stands, the first run writes both again |

## Cross-batch checks

- **Trust fails closed.** A store error or an unexpected Kotlin exception is `NotTrusted`, so `ServerUnreachable`; the check comes
  before the first request that carries a token, and a reused connection is checked again at every run.
- **Sign-in return.** The state is compared before anything is sent; an accepted attempt is cleared, so a code works once; the
  code's form and the address's length are checked. No code, verifier or token reaches a log, the status or Dart.
- **Lock order.** `exchange_code` and `sign_out` take the run lock, then the connect lock; `run` does the same. The new connection
  in `exchange_code` takes the connect lock after the session is stored, with the run lock still held.
- **Contracts.** `backup_core.md` 1.3.0 and `status_channel.md` match the code; the wire names of `PauseReason`, `ServerTrust`
  and `AccessLevel` agree between Dart, Kotlin and Rust.
- **File length.** The sign-in tests were split: the phone of the tests moved to `support/phone.rs` and the trust tests to
  `trust.rs`, so `session.rs` stays under the cap.

## Left as it is

- `StatusChannel.snapshot()` reads the checkpoint on the main thread every 2 s during a run. No long write transaction exists
  today; a long one would freeze the screen for its length.

## Checks of the fixes

- `mobile_backup` tests: 92 pass. The two new ones fail without the fix in `backup_core.rs` and pass with it. Two tests that need
  the first connection of a process start a new one now (`Phone::restart`), since the sign-in connects. Clippy is clean.
- Virtual phone, Android 14: `test_trust.py`, `test_sign_in.py`, `test_app.py`, 7 of 7.
- CI parity: mobile checks, web lint and the Rust legs green. The server's test-clock leg failed once: in
  `composition_scheduling`, 2 of 6 tests found "the API database pool" unavailable, right after the phone stack was taken down.
  It then passed in 3 of 3 runs of that file and in one run of the whole leg. Nothing of the server changed here.
