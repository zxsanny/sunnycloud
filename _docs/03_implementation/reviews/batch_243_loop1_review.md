# Code Review Report
**Batch**: AZ-4682 | **Date**: 2026-12-17 | **Verdict**: PASS

## Findings

| # | Severity | Category | Location | Finding | Outcome |
|---|----------|----------|----------|---------|---------|
| 1 | Low | Maintainability | `web/src/pages/account/view.ts`, `web/src/pages/admin/dataServers.ts` | A third copy of the same date-and-time format would have been added | fixed: one `formatDateTime` in `lib/format` |

## Checked
- **What other users learn**: the date of an account whose name another account has too, and nothing for the rest (owner, D9). That also
  tells that a second account of this name exists, even a disabled one that is not in the list, or the caller's own.
- **Same name** means equal in any letter case, with the collation that the search uses.
- **The right person gets access**: the share goes to the id of the row, as before. The date is in the names of the buttons too, so a
  screen reader tells the two apart.
- **Old clients**: the field is added to two answers. The web app is served by the same server; no other client reads them.
- **Cost**: one look through the accounts for each person shown, at most 20 in the search.
- **Simplicity**: no new table, column, route or setting.
