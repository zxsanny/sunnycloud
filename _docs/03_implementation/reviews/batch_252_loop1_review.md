# Code Review: batch 252 (loop 1)

**Scope**: working tree for AZ-4518 part C (database TLS, bundle format 2, certificate source)
**Level**: medium
**Verdict**: PASS after fixes

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | Low (Bug) | `src/components/21_data_server/src/receiver/state.rs` | Joining certificates byte for byte breaks the PEM when a certificate file lacks its final newline (a renewal's `next.crt`), so libpq could not read `sslrootcert` | Fixed: `pem_bundle` ends each certificate with a newline; the seal test uses a `next.crt` without one |
| 2 | Low (Bug) | `deploy/compose.yml` | `db-tls` made a new key when only the certificate was missing, silently re-keying the database and breaking every standby's TLS check | Fixed: a new pair only when the key is missing; key without certificate exits 1 with a message (proved on a throwaway volume) |
