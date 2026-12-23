# Batch Report

**Batch**: 287 (chat task of 2026-12-21, no loop)
**Tasks**: AZ-4735_space_limits_on_the_admin_page (the space limit of each server is set in the web app)
**Date**: 2026-12-21

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4735_space_limits_on_the_admin_page | Done: table `server_space_limits`, port `SpaceLimits`, two admin routes, "Server limits" on Quotas; the setting of AZ-4734 removed | migration, contracts, 04, 07, 11, 12, 21, web, docs | 04 writer 1 and unit 1 extended, 07 2, 11 1, 21 1, web 1 | none open |

## Code Review Verdict: PASS

- Security: both routes are admin-only at the route and in 07; a member and a device token get `Forbidden`. The table answers
  only system scope. Statements are bound, the server name is `main` or a UUID.
- A data server whose replica has no such table (a main server of an older release) keeps copying with its own limit and logs it.
- The migration only adds a table; the previous release cannot start on the newer schema, so the way back is a database restore.

