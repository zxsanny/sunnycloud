---
kind: queue-item
order: 500
source: operator question, 2026-12-16 (chat, "post-quantum safe encryption"); security_report.md 2026-11-30, long-term list
origin: agent
depends_on: []
status: blocked
blocked_on: D61 (which TLS library gives the Rust clients X25519MLKEM768)
created: 2026-12-16
scanned: 2026-12-20
---
# Post-quantum key exchange on every connection

## Problem
Someone who records traffic today could read it once quantum computers break X25519. Stored files, the vault and the key
transfer between data servers (D17) are not affected: they use 256-bit symmetric keys or a hybrid exchange. Connections
are, where the hybrid group X25519MLKEM768 is missing. Checked on 2026-12-16:

- Browser to Cloudflare (`drive.zxsanny.com`): accepted.
- Our own clients: `rustls` is built with the `ring` provider, which has no ML-KEM (`src/Cargo.toml`, and the crates
  `sync-core`, `desktop/daemon`, `worker`, `01_identity`, `11_http_api`).
- Cloudflare to rig: rig's nginx 1.24.0 uses OpenSSL 3.0.13, which has no ML-KEM (OpenSSL 3.5 has it). That the origin
  connection goes through this nginx was not checked again.

## Outcome
The desktop and phone apps and the connection from Cloudflare to the origin agree on X25519MLKEM768, and still connect to
a server that does not offer it.

## Code sections
`src/Cargo.toml` (rustls features and provider), the crates above, the Android, iOS, macOS and Windows builds
(`aws-lc-rs` needs a C toolchain, on some targets CMake or NASM); `deploy/rig/` for the origin.

## Acceptance checks
A client of each platform reports X25519MLKEM768 against a server that offers it, and connects with X25519 to one that
does not. `openssl s_client -groups X25519MLKEM768` succeeds against the origin. App size before and after is recorded.

## Needs
None for the origin: rig runs OpenSSL 3.5 since 2026-12-19 (`_docs/04_deploy/rig_runbook.md:3`,
`_docs/gotchas/cloudflare-post-quantum-only-breaks-rig.md:15`); only its `openssl s_client` check is left. The iOS build
and handshake check run on the owner's Mac.

## Constraints
- One TLS provider in the workspace, not two.

## Decisions

### D61 Which TLS library gives the Rust clients X25519MLKEM768 (needs attention: cryptography)
Evidence: every Rust TLS user takes rustls with `ring` (`src/Cargo.toml:59`; providers at `src/sync-core/src/tls.rs:94`,
`src/components/01_identity/src/outbound/mod.rs:79`, `src/components/03_transfer/src/import/drive/google.rs:110`,
`src/components/11_http_api/src/doctor/connect.rs:54`, `src/components/21_data_server/src/https.rs:53`,
`src/components/21_data_server/src/tunnel_client.rs:231`, `src/desktop/daemon/src/updater/fetch.rs:34`,
`src/worker/src/api/mod.rs:36`). The 2026-11 reason for `ring` ("aws-lc is outside the licence allowlist",
`_docs/03_implementation/batch_08_loop1_report.md:42`) no longer holds: aws-lc-sys's licences are all in `src/deny.toml:21-29`
(not yet run through `cargo deny`).

| | A: `aws-lc-rs` (rustls default) | B: `ring` + own hybrid group (`ml-kem` crate) |
|---|---|---|
| Reversible | yes (a new app build) | yes |
| If it is wrong | outage (a build or an old middlebox), never weaker than X25519 | a bug in our own composition; X25519 stays the floor only if done right |
| Standard | rustls's own default provider | own invention on an unaudited crate |
| Cost | larger native libraries (not measured; about 1 MB+ each); C build, CMake where no pregenerated bindings exist (armv7 Android, iOS simulator: not verified) | smallest |
| Manual steps | iOS build and check on the owner's Mac | same |

Second opinion (independent Opus agent, 2026-12-20): agrees on A. It found the origin half already settled by the rig
upgrade. Recommendation: A, decided by "an option that is our own crypto loses" (`design-decisions.md` §Priority).
