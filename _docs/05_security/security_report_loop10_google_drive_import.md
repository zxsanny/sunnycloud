# Security Audit Report — Google Drive import (loop 10)

**Date**: 2026-12-20
**Scope**: the code of loop 10's commits (AZ-4721 to AZ-4726, AZ-4731, AZ-4732): OAuth connect in 01, the sealed
token (04), the Drive client, plan, copy, sync and picker in 03, progress in 05, the erase revoke in 07, the routes and
frames in 11, four migrations, the compose secret files and the web page. Full mode, pre-selected by the loop plan.
The repository-wide audit of 2026-11-30 stays as it is in the other files of this folder.
**Verdict**: PASS_WITH_WARNINGS

## Summary

| Severity | Count |
|----------|-------|
| Critical | 0 |
| High     | 0 |
| Medium   | 1 |
| Low      | 3 |

## Dependencies

No new crate in `src/Cargo.lock`: 01 and 03 now use workspace crates already locked (`reqwest` with
`rustls-no-provider`, `rustls`, `rustls-platform-verifier` 0.7.1, `zeroize`, `futures-util`, `serde`).
`cargo deny --locked check advisories`: advisories ok. Web: `bun audit --audit-level=high`: no vulnerabilities
(302 packages).

## OWASP Top 10 Assessment

| Category | Status | Evidence |
|----------|--------|----------|
| Broken Access Control | PASS | every new route `AuthClass::SessionOnly` with the caller's own principal (`registry/imports.rs`, `signin/google_drive.rs`); row-level security on the five new tables (`migrations/20261220*.up.sql`); frames filtered by account (`realtime/drive_frames.rs`); a vault target refused (`import/plan.rs`) |
| Cryptographic Failures | PASS (F3 Low) | refresh token sealed under the master key with the account in the AAD (`drive.rs` `token_aad`, `keyring/sealer.rs`) |
| Injection | PASS | the Drive `q` parent and every chosen folder id checked by `is_drive_id` before use (`folders.rs`, `service.rs`); ids sent as encoded path segments (`google.rs`) |
| Insecure Design | FAIL (F1 Medium) | no ceiling on a listing's items or pages |
| Security Misconfiguration | PASS | client id and secret from compose secret files, empty placeholders on rig, `secrets/` ignored |
| Vulnerable Components | PASS | advisories ok |
| Identification and Authentication Failures | PASS | state bound to session, browser cookie and account, one-time with expiry; PKCE S256; fixed redirect URI and Host check (`drive.rs`, `sign_in/rules.rs`) |
| Software and Data Integrity Failures | PASS | no new download or update path; Google answers are size-capped and parsed as typed JSON |
| Security Logging and Monitoring Failures | PASS for audit, F2 Low | two audit events with ids only (`audit_events.rs`); file paths in error logs |
| SSRF | PASS | fixed Google base URLs, HTTPS only, no redirect, no proxy, timeouts and body caps (`google.rs`, 01 `outbound`) |

## Findings

| # | Severity | Category | Location | Title |
|---|----------|----------|----------|-------|
| F1 | Medium | Insecure Design (DoS) | `03_transfer/src/import/drive/planning.rs:57-79`, `syncing.rs:155-181` | A listing or change list has no ceiling on items or pages |
| F2 | Low | Logging (personal data) | `planning.rs:131-136`, `import/write.rs:51,182,185,279`, `google.rs:429`; logged at `job.rs:215` | The person's Drive paths in ERROR log text |
| F3 | Low | Cryptographic hygiene | `01_identity/src/provider/google_drive.rs:402,410,426,445` | Some token copies are dropped without zeroizing |
| F4 | Low | Insecure Design | `01_identity/src/drive.rs:338-372` | A failed revoke at disconnect or erase is not retried |

### Finding Details

**F1: a listing has no ceiling** (Medium / Insecure Design)
- Location: `planning.rs:57-79` collects every page of `files.list` until Google stops sending a page token; the
  plan and its rows are built from that list in memory. `syncing.rs:155-181` reads the change list the same way. Only
  one page is capped (8 MiB, `google.rs:33`), and the lease is renewed after every page.
- Impact: one person with a very large Drive (or "include shared" over large shared folders) makes one job cycle
  hold gigabytes, which can stop the server for everyone; a repeating page token would loop.
- Remediation: a ceiling on items and pages per listing (and per change read), past which the run ends with a
  failure the page shows; stop when Google repeats a page token. Queue item `_docs/02_tasks/backlog/google-drive-listing-ceiling.md`.

**F2: Drive paths in error logs** (Low / Logging)
- Location: faults whose text holds `file.path.join("/")` (`planning.rs:131-136`, `write.rs`) or a serde message
  quoting Google's answer (`google.rs:429`) reach `log_error!(err = …)` at `job.rs:215-219`.
- Impact: a person's file names in the server's ERROR log.
- Remediation: put the Drive id or the plan ordinal in fault texts; cut serde messages to line and column. Same queue
  item as F1.

**F3: token copies not zeroized** (Low)
- Location: the revoke body copied into a plain `Vec` (`google_drive.rs:445`); oauth2 token values and the token
  response dropped as they are (`:402,410,426`).
- Impact: only to someone who can read the process memory or a core dump.
- Remediation: a `Zeroizing<Vec<u8>>` body where the library allows; otherwise accept and note the residue.

**F4: a failed revoke is not retried** (Low)
- Location: the row is deleted, then one best-effort revoke (`drive.rs:338-372`, AZ-4732 outcome 1 by design).
- Impact: after a Google outage the grant stays valid at Google; a backup taken earlier holds its sealed token.
  Google drops an unused grant after six months.
- Remediation (later): count `google drive token deleted but not revoked` in the doctor or a metric.

## Not verified here

The browser-binding cookie `begin` reuses (`registry/signin/cookie.rs`) is the sign-in cookie reviewed in the
2026-11-30 audit. Not checked in this audit: that a move by Keep in sync (`syncing.rs:217`, `TreeService::update_node`)
cannot put a file into a vault, and that a target folder moved into a vault after planning refuses the next copy. Both
are carried into the queue item of F1.

## Recommendations

- Short-term (Medium): F1 and F2, one queue item.
- Long-term (Low): F3, F4.

Method: dependency scan run here; the code review was a read-only sweep by an independent agent, its citations
checked by the parent for F1 and F2.
