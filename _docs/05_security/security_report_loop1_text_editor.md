# Security Audit Report — web text editor

**Date**: 2026-12-14
**Scope**: the diff of AZ-4635 (`85d77f8..HEAD` without `_docs/`), answering lite triggers T2 and T3. The
repository-wide audit of 2026-11-30 and its findings stay as they are in the other files of this folder.
**Verdict**: PASS_WITH_WARNINGS (1 Low)

## Summary

| Severity | Count |
|----------|-------|
| Critical | 0 |
| High     | 0 |
| Medium   | 0 |
| Low      | 1 |

## Dependencies

No manifest or lockfile changed. `bun audit` in the web CI job: no vulnerabilities (302 packages).

## Static analysis of the changed code

| Check | Result | Evidence |
|---|---|---|
| Injection, XSS | pass | the file's text is bound to a `textarea`; name and notices are escaped Svelte text; no `{@html}` or `innerHTML` |
| Active content | pass | HTML, SVG, XML and JavaScript are not in the extension list (`lib/files/textFile.ts`), so AC-47 holds |
| Authorization | pass | no new endpoint; a save names a parent and a base revision, which the server checks against the signed-in account; an unknown or foreign base is ignored (`commit_service.md`) and the foreign parent is refused |
| Input bounds | pass | the editor reads at most 2 MiB by range and refuses to send more |
| Logs | pass | the one `console.error` carries the stream error, not the content |
| Redirects | pass | the `return` path of the sign-in redirect is unchanged |

## OWASP Top 10:2025, for this diff

| Category | Status |
|---|---|
| A01 Broken Access Control | PASS |
| A02 Security Misconfiguration | N/A: no configuration or header changed |
| A03 Software Supply Chain Failures | N/A: no dependency changed |
| A04 Cryptographic Failures | N/A: vault files are not edited |
| A05 Injection | PASS |
| A06 Insecure Design | PASS_WITH_WARNINGS: F1 |
| A07 Authentication Failures | PASS_WITH_WARNINGS: F1 |
| A08 Software or Data Integrity Failures | PASS: a save builds on the revision read, so nothing is overwritten unnoticed |
| A09 Logging and Alerting Failures | N/A |
| A10 Mishandling of Exceptional Conditions | PASS: a failed read or save keeps the text and says so |

## Configuration and infrastructure

No deploy, CI or container file changed.

## Findings

| # | Severity | Category | Location | Title |
|---|----------|----------|----------|-------|
| F1 | Low | A07 | `src/web/src/app/handleApiError.ts` | Unsaved text stays on screen after the session ends |

**F1** (Low, accepted)
- Description: when the session ends while the editor holds unsaved text, the page no longer redirects to sign-in,
  so the file's text and the folder behind it stay visible until the user saves or discards.
- Impact: someone at that unlocked browser can read what was already on screen before the session was revoked. No
  request succeeds without a new sign-in. If another account signs in on the same browser and presses Save, the text is
  uploaded to that account's staging area, the commit is refused and the staged bytes expire.
- Remediation, if wanted: hide the text behind a "sign in to continue" cover until the same account is signed in.
- Why accepted: the alternative was losing the user's text (AC-83); reversible in web code.
