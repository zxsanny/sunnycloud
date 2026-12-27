# Batch Report

**Batch**: AZ-4928 (loop 45)
**Tasks**: AZ-4928_post_quantum_key_exchange
**Date**: 2026-12-27
**Tracker**: AZ-4928, In Progress (read back); In Testing after the commit

## Task Results

| AC | Status | Proof |
|----|--------|-------|
| AC-1 | Done | `sync-core/src/tls.rs`: the real client configuration agrees on X25519MLKEM768 without a second round trip; the real client against drive.zxsanny.com, seen in the ServerHello |
| AC-2 | Done | same file: a server with X25519 only |
| AC-3 | Done | `ring` is in no build (`cargo tree`, all features and targets) and banned in `src/deny.toml`; signing for Sign in with Apple moved too |
| AC-4 | Linux and local checks done; Android and the library sizes come from CI | see below |
| AC-5 | Done | `openssl s_client` against rig's nginx: X25519MLKEM768 negotiated, X25519 also accepted |

The other clients (01, 03, 06, 11, 21, worker, updater) take the same `default_provider()`, whose order comes from one feature
of the workspace's `rustls` (`prefer-post-quantum`); they have no handshake test of their own.

## Tests

- `sync-core`, `sunnycloud-daemon`, `mobile_backup`: 763 of 767 passed. The four others (two folder watch tests, the keyring's and
  the parser's time limits) ran while the power guard had cut the run to one core; on a calm server 4 of 4 passed.
- `identity`, `data-server`, `worker`, `http-api`, `admin`, `sharing`, `transfer`: 1,936 of 1,936 passed.
- Clippy of every changed crate, format, `audit.sh`, the five quick checks, the phone notices: passed.
- Not run locally: the full workspace, coverage and the feature legs (CI runs them after the push).

## Code Review Verdict: PASS

By the author, no independent reviewer. One provider in one place; no behaviour besides the offered groups changes.

## Discovered during implementation

| finding | handling | clear |
|---------|----------|-------|
| `aws-lc-sys` ships ready bindings for every target we build, so no `bindgen` or CMake is needed on Linux | none | clear |
