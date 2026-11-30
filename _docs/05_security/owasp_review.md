# OWASP Top 10 Review

**Date**: 2026-11-30
**List used**: OWASP Top 10 2025 (A01 Broken Access Control, A02 Security Misconfiguration, A03 Software Supply Chain Failures, A04 Cryptographic Failures, A05 Injection, A06 Insecure Design, A07 Authentication Failures, A08 Software or Data Integrity Failures, A09 Security Logging and Alerting Failures, A10 Mishandling of Exceptional Conditions). SSRF is part of A01 in this edition.

Finding ids: `S` = server code, `C` = client code (`static_analysis.md`), `I` = infrastructure (`infrastructure_review.md`), `D` = dependencies (`dependency_scan.md`).

| Category | Status | Evidence / findings |
|---|---|---|
| A01 Broken Access Control | **FAIL** | **Code: PASS.** The principal decides the account, RLS is set on every transaction, device scopes cannot reach admin, IPC sockets are 0700/0600 and the Windows pipe has a DACL. **Host: FAIL.** I1 (Critical): a decoder that has been exploited reaches the Docker API, the secrets and `~/.ssh`. Lows: S10, C8. |
| A02 Security Misconfiguration | **FAIL** | I3 (High), I8 (Medium). Lows: I9, I10, I12, I14, S7, C5, C6. The API also listens in plain HTTP on the LAN address (`192.168.88.100:8080`, live `ss -ltn`). |
| A03 Software Supply Chain Failures | **FAIL (Medium)** | I6 (Medium), C2 (Medium), D1 (Low; CI advisories job red), D2 (Low). Strong points: SHA-pinned actions, digest-pinned images, cargo-deny/audit, bun audit, gitleaks over the full history. |
| A04 Cryptographic Failures | **FAIL (Medium)** | S2 (Medium), I4 (Medium), I7 (Medium), C1 (Medium, design). Lows: S5, C4. The primitives are modern: XChaCha20-Poly1305, Argon2id, BLAKE3, Ed25519, ECDSA P-256, TLS 1.3. |
| A05 Injection | **PASS** | Static SQL with bind parameters only. No shell or user-string `Command`. No `{@html}`/`innerHTML`. The decoder takes input through an fd with format whitelists. |
| A06 Insecure Design | **FAIL (Medium)** | S1 (Medium), C1 (Medium). Low: S6. I2 (High, no backups) is an operational design gap. |
| A07 Authentication Failures | **FAIL (Medium)** | S1, S3 and I5 (Medium). Lows: S8, C4. Strong points: OIDC with state, nonce, PKCE and cookie binding; refresh-reuse detection; HttpOnly `__Host-` cookies; the web client never sees a token. |
| A08 Software or Data Integrity Failures | **PASS_WITH_WARNINGS** | BLAKE3 per block plus a roll-up hash. The offline Ed25519 update manifest refuses to sign on CI. Lows: C3, C7, C9, I13. |
| A09 Security Logging and Alerting Failures | **FAIL (Medium)** | S4 (Medium): the runtime role can purge the audit log. Lows: I11, S9. |
| A10 Mishandling of Exceptional Conditions | **PASS** | Panic layer, opaque 500 responses, a fail-closed clock, bounded bodies, frames and IPC lines, and typed errors. |

Cross-reference with `_docs/00_problem/security_approach.md`:

| Requirement | Met? | Gap |
|---|---|---|
| Decoders have no network, no credentials and no blob mount | **No** | Not met on the live host (I1). Only the container form meets it. |
| TLS on all connections | **Partly** | Visitor-facing: yes. Cloudflare to origin: not authenticated (I4). Internal hops: plaintext (S2). |
| Audit log is insert and select only for the runtime role | **No** | S4 |
| More than 10 failed sign-ins per minute per IP are rejected | **Bypassable** | S1, I5 |
| End-to-end hash verification on every transfer | **Mostly** | C3 |
| Secrets never come from git | **Doc drift** | Decision D15 keeps SOPS ciphertext in git (I7) |
| Update manifest signed offline with Ed25519 and pinned to two keys | **Yes** | The keys are not pinned yet, so every manifest is refused today |
