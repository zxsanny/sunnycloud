# Security audit — loop 45: aws-lc-rs instead of ring

Scope: the diff of AZ-4928. Date: 2026-12-27. **Verdict: PASS**, no finding above Low.

| Check | Result |
|-------|--------|
| Dependencies | `cargo audit` and `cargo deny` pass: no advisory for aws-lc-rs 1.20.0, aws-lc-sys 0.48.0, their licences are allowed; no new ignore entry |
| Cryptographic failures | Key exchange is stronger or equal: the hybrid is as strong as X25519 if ML-KEM breaks. Certificates are still checked by the platform verifier; the TLS versions of every client are unchanged |
| Downgrade | A server without the hybrid gets X25519; TLS 1.3 protects the choice in the handshake |
| Secrets | The Apple `.p8` key is read and signed as before; errors carry no part of it (tests pass) |
| Integrity of the supply chain | Versions and checksums in `Cargo.lock`; the build compiles C code from the crate, and ships NASM objects for Windows that Amazon built |
| Untrusted input | Certificates and handshakes are parsed by the same `rustls` and `webpki` as before |

| # | Severity | Finding | Remediation |
|---|----------|---------|-------------|
| 1 | Low | More C and assembly code in the clients than with `ring`; a fault there needs a quick update | `audit.sh` runs in CI on every push; Dependabot is on |

OWASP groups that the diff does not touch (access control, injection, logging, SSRF): not re-checked.
