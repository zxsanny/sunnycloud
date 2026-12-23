# Security Audit Report: replacing published secrets (loop 8, AZ-4760)

**Date**: 2026-12-23
**Scope**: `rig-deploy.sh replace-secrets`, `rig-secrets.sh --replace`, `google-secret-probe.sh`, the encrypted store and its
documents. The only application source change is the shown name of the Google provider (`sign_in/link.rs`); no dependency, image, header or CI file changed, so those phases have nothing new to scan.
Reviewed by the session that wrote the scripts; no independent review.
**Verdict**: PASS_WITH_WARNINGS

| Severity | Open |
|----------|------|
| Critical | 0 |
| High | 0 |
| Medium | 1 (accepted by the owner) |
| Low | 1 (accepted) |

## Assessment

| Category | Status | Evidence |
|----------|--------|----------|
| Cryptographic Failures | F1 Medium | the store is SOPS + age; what opens it is a key file without a passphrase |
| Injection | PASS | arguments reach rig through `printf %q`; the Key ID must match `[A-Z0-9]{10}` before it is written to `.env` |
| Security Misconfiguration | F2 Low | uploads are written with umask 077 and removed after use, also when a step fails |
| Authentication Failures | PASS | an unusable value is refused before a write; the Google sign-in was seen in the live database; an Apple identity was linked there with the new key |
| Logging Failures | PASS | the scripts print names only; checked with marker values in a stand-in run and in the live run's output |
| Access Control, Insecure Design, Components, Integrity, SSRF | not affected | nothing in the diff |

## Findings

| # | Severity | Title | Status |
|---|----------|-------|--------|
| F1 | Medium | New values are public ciphertext again: whoever gets one of the two age private keys, also through Archangel, reads them all | accepted by the owner 2026-12-23 (decision S1). Remediation: age keys for this project only, with a passphrase or hardware (I7 of `infrastructure_review.md`) |
| F2 | Low | Secret files on rig are mode 0444 inside a 0700 folder | accepted before this loop (`rig-secrets.sh` header): containers with other uids must read them |

`revisit-security` row of AZ-4760: checked, stays open as F1. The open rows of other loops touch no file of this one.
