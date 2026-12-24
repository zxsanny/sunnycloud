# Batch AZ-4787, AZ-4788, AZ-4789 (loop 36, branch dev): people without an account send files

| Task | Result |
|---|---|
| AZ-4787 the link: made, limited, revoked by the owner; opened by a visitor | done (`7e7a46b4`) |
| AZ-4788 the server takes the files | done (`9a9d759d`) |
| AZ-4789 the owner's dialog and the visitor's page | done |

The preset sizes are decimal (10 GB by default), because the app shows decimal units everywhere; AC-101 said 10 GiB and was corrected.

## Review
One independent reader of the whole diff: 1 High, 1 Medium, 6 Low, all fixed (`_docs/05_security/security_report_loop36_upload_links.md`
has the security ones). The others: a dropped connection right after the password ended the page; a full disk looked like a bad
connection; each wait for a free place read the whole file again; a cancel that met a failure was ignored; an old wait could
send a file twice.

## Checks (2026-12-24)
- Server: format, layering, clippy (workspace, and the server with `vault`): clean; 4,966 tests of the workspace and 296 of the
  server with `vault`: pass.
- Web: types, lint, 1,632 tests: pass. Smoke walk 14/14 (before the fixes of the review); the browser test of the upload link runs
  against the fixed server in containers, Chromium and Firefox.
- Not run: checks on GitHub (N25).
