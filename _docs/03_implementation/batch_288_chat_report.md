# Batch Report

**Batch**: 288 (chat task of 2026-12-22, no loop)
**Tasks**: AZ-4736_team_setup_on_the_admin_page (teams on the admin page, ADR-022)
**Date**: 2026-12-22

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4736_team_setup_on_the_admin_page | Done: `accounts.kind`, `TeamAccounts` (01), `TeamAdmin` (07), six admin routes (11), Admin, Teams (web); AZ-4474..4500 retired | migration, contracts, 01, 07, 11, 12, web, docs | 07 1 unit, 12 1 pipeline (real server), web 3, 11 matrices extended | none open |

## Code Review Verdict: PASS

- Security: access to team files is the one check of in-place sharing (02); teams add no second check. Nobody signs in as
  a team: no identity is inserted for one, and a re-bind invite for a team is refused at redemption (`lock_person`).
  Every team route is admin-only at the route and in 07; a team account cannot be added as a person.
- A team whose folder could not be made is put up for deletion at once; the failure is logged.
- Teams are kept out of the admin user list, the people picker and the sign-up count; the deletion purger still sees
  them (it lists every `deleting` account).
- The migration adds one column with a constant default: no rewrite of `accounts`. The previous release cannot start on
  the newer schema, so the way back is a database restore.
