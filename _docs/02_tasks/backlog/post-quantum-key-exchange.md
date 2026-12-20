---
kind: queue-item
order: 500
source: operator question, 2026-12-16 (chat, "post-quantum safe encryption"); security_report.md 2026-11-30, long-term list
origin: agent
depends_on: []
status: blocked
blocked_on: D58 (which TLS provider gives the Rust clients X25519MLKEM768, and how the origin gets it), N22 (root on rig)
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
Root on rig for a newer OpenSSL or another TLS end (operator).

## Constraints
- One TLS provider in the workspace, not two.
