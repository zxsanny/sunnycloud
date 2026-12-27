# Smoke — loop 45

SMOKE: PASS (agent-verified)

- [x] The real sync client (built from this change) connects to https://drive.zxsanny.com, the certificate is accepted, the server
      answers `server-info`, and the ServerHello names X25519MLKEM768
- [x] rig's nginx on port 443 agrees on X25519MLKEM768 and, when asked, on X25519
- [x] A server without the hybrid: X25519 (test in `sync-core/src/tls.rs`)

No local stack was started: no route, page or server setting changes.

## For the operator

Nothing here. The builds for iPhone, macOS and Windows are N32 in `_docs/OPERATOR_TODO.md`.
