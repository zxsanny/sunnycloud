# Security report — loop 42: activity log and deleting a person (AZ-4844 to AZ-4847)

**Date**: 2026-12-25 | **Scope**: the diff of the four tasks, read by the author and by an independent reviewer | **Verdict**: PASS_WITH_WARNINGS

| # | Severity | What | State |
|---|----------|------|-------|
| 1 | Medium | With `audit_retention` under 90 days the pages promised a shorter time than the server keeps (its purge has a floor of 90 days) | fixed: never under 90; test |
| 2 | Medium | "What administrators can see" left out connected devices, Google Drive, lent computers and the IP address at a limit | fixed; the privacy page names administrators as readers |
| 3 | Medium | A failed `import` or `rewrap` could end with "the command did its work" when the log entry failed too | fixed: the real error wins; commands that did their work print it, with exit 1; test |
| 4 | Medium | The filters for a person and a kind have no index of their own, so a quiet person reads the whole table | accepted: only administrators can ask, 100 rows a page, the database's 30 s limit stands. Add indexes when a log passes about a million entries |
| 5 | Low | The delete dialog could be closed while the request ran, and then hide a refusal | fixed |
| 6 | Low | A six-digit year left the tab loading for ever | fixed; test |
| 7 | Low | A disconnected device was never recorded | fixed, in the same transaction; test |
| 8 | Low | "Opened a public link" was written for a download; a missing file was called damaged | fixed |
| 9 | Low | An import that fails after it created only folders leaves no entry | accepted: no file changed |

## Checked
- The list and the deletion both ask for an administrator's web session before any read; a device token and a member get 403.
- The answer holds no file, link, version, session or invite id. Detail codes are on an allow-list, so a new one stays out until
  somebody adds it. The address is given only for a limit that was hit.
- The last-administrator guard locks the administrators in the same transaction: two who delete each other cannot leave none.
- Deletion, the end of every sign-in and the log entry commit together. Open pages end within seconds (the sign-in cache).
- The typed name is a guard against a slip, checked in the page only (D88); the server checks the role.
- No new dependency, no new outbound address, no migration.
