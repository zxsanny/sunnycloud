# Batch Report

**Batch**: 194
**Tasks**: AZ-3996_tls_trust_bridge
**Date**: 2026-12-11
**Tracker**: AZ-3996 In Testing with this commit
**Last cumulative review**: batches 189-191; this batch closes 192-194, reviewed next

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3996_tls_trust_bridge | Done; AC-1 and part of AC-4 not run on the emulator (below) | `src/sync-core`, `src/mobile_backup`, `src/mobile`, `tests/consumer/android` | 3 Rust, 4 Dart, 1 Kotlin extended, 2 new on the phone | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 public certificate, `System` | Not run on a phone | The test stack has no publicly trusted certificate. The core's `System` answer is covered with a fake store (`session.rs`); the Android answer for a system certificate is not exercised |
| AC-2 user-added CA, warning that stays | Pass | `test_trust.py`: the warning in Settings, again after a kill; every phone sign-in passes the warning at sign-in (`Phone.sign_in_at`); `session.rs`: `UserAdded` kept across a restart of the core |
| AC-3 removed CA refused | Pass | `test_trust.py`: the certificate removed while the app runs, three new photos, "Last error: server unreachable", nothing on the server; `session.rs`: a client whose certificate is no longer trusted is dropped |
| AC-4 no cleartext, no downgrade | Partial | `test_app.py` (release build): an http address is refused with no packet to it. The redirect and the TLS 1.2-only server are covered by sync-core's tests (`connect_transport.rs`), not on the phone |

## Design

- sync-core keeps what its platform verifier accepted in the last full handshake (`HttpSyncClient::server_certificates`). No second
  verifier and no own trust list: the verifier still decides whether a connection is made.
- `mobile_backup` asks the host's new `TrustStore` (a foreign trait, like `SessionStore`) about that chain after every connection
  and at the start of every run. The answer is stored with the account, so the warning survives a restart.
- Android's `PhoneTrustStore` checks the chain again against the store as it is now (`X509TrustManagerExtensions`) and calls a
  server `UserAdded` when the verified path ends at a certificate the user added. A chain it no longer accepts drops the connected
  client: an open HTTP/2 connection or a resumed TLS session would otherwise never look at the store again.
- The sign-in stops once per address at the warning, with "Sign in anyway"; Settings shows it below the account. The text is new
  and goes to the owner for review (`src/mobile/lib/src/ui/trust_warning.dart`).
- A run that gets no connection now says so in the status: `last_error` "server unreachable" with a reference.
- `ConnectError` moved to its own file, so `client.rs` stays under 500 lines.

## Known

- A removed or expired certificate reads "server unreachable", like a server that is down: sync-core's `ConnectError` has no
  variant for a refused certificate, and adding one changes the error the desktop app shares.
- A server that was `System` and later shows a user-added certificate (for example a proxy on the network) is marked `user_added`
  at the next run. The warning then shows in Settings only, not on the Backup screen.

## Test Suite

Rust: `mobile_backup` 120 tests and `sync-core` with `test-support` pass; clippy on both crates is clean. Mobile CI checks: the
Flutter tests (43), the Kotlin unit tests and the binding drift check pass.

Virtual phones: `test_trust.py`, `test_app.py`, `test_sign_in.py` on Android 14, 13 and 11 and `test_screens.py` on Android 14:
Android 14 9 of 10 at first; 13 and 11 6 passed, 1 skipped each (their Chrome is older than the web app needs). The one failure was
`test_the_app_starts_again_after_each_of_ten_kills` on Android 14: after one kill the app's process was not back within the
test's 20 s, right after the APKs had been built on the same machine. It passed on 13 and 11 and in 3 of 3 runs on 14 afterwards;
nothing in this change runs at the app's start. Left as it is. Not repeated: the photo, session, reinstall, first-sync and
automatic-backup tests, which use the trust only through the same connection path the trust tests cover.
