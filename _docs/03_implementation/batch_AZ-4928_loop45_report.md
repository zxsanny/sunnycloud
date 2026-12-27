# Batch Report

**Batch**: AZ-4928 (loop 45)
**Tasks**: AZ-4928_post_quantum_key_exchange
**Date**: 2026-12-27
**Tracker**: AZ-4928, Done (read back)

## Task Results

| AC | Status | Proof |
|----|--------|-------|
| AC-1 | Done | `sync-core/src/tls.rs`: the real client configuration agrees on X25519MLKEM768 without a second round trip; the real client against drive.zxsanny.com, seen in the ServerHello |
| AC-2 | Done | same file: a server with X25519 only |
| AC-3 | Done | `ring` is in no build (`cargo tree`, all features and targets) and banned in `src/deny.toml`; signing for Sign in with Apple moved too |
| AC-4 | Done; the iPhone, macOS and Windows builds are N32 | CI run 52083047245: every job passed |
| AC-5 | Done | `openssl s_client` against rig's nginx: X25519MLKEM768 negotiated, X25519 also accepted |

The other clients (01, 03, 06, 11, 21, worker, updater) take the same `default_provider()`, whose order comes from one feature
of the workspace's `rustls` (`prefer-post-quantum`); they have no handshake test of their own.

## Tests

- `sync-core`, `sunnycloud-daemon`, `mobile_backup`: 763 of 767 passed. The four others (two folder watch tests, the keyring's and
  the parser's time limits) ran while the power guard had cut the run to one core; on a calm server 4 of 4 passed.
- `identity`, `data-server`, `worker`, `http-api`, `admin`, `sharing`, `transfer`: 1,936 of 1,936 passed.
- Clippy of every changed crate, format, `audit.sh`, the five quick checks, the phone notices: passed.
- The full workspace, coverage, the feature legs, Android and the images: CI run 52083047245 on e7a4d54a, all passed.

## Size of the phone library (`libmobile_backup.so`, bytes)

| ABI | before (f8311d0e) | after (e7a4d54a) | more |
|-----|-------------------|------------------|------|
| arm64-v8a | 11,817,120 | 13,447,568 | 1.63 MB (14 %) |
| armeabi-v7a | 8,857,856 | 9,814,444 | 0.96 MB (11 %) |
| x86_64 | 11,550,640 | 13,938,064 | 2.39 MB (21 %) |

## Code Review Verdict: PASS

By the author, no independent reviewer. One provider in one place; no behaviour besides the offered groups changes.

## Discovered during implementation

| finding | handling | clear |
|---------|----------|-------|
| `aws-lc-sys` ships ready bindings for every target we build, so no `bindgen` or CMake is needed on Linux | none | clear |
