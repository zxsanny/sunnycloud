---
loop: 41
branch: dev
---
# Admins see whether each person's sign-in is still checked

**Task**: AZ-4825_sign_in_check_visible
**Description**: The admin user list shows when the provider last confirmed a person, that it refused them, or that they are not checked
**Complexity**: 3 points
**Dependencies**: AZ-4824
**Component**: contracts, 01 identity, 07 admin, 11 http_api, 16 web_app
**Tracker**: AZ-4825
**Epic**: AZ-3646

## Acceptance Criteria

- **AC-1**: `GET /api/v1/admin/users` gives each person `sign_in_check`: `{state: "confirmed"|"refused"|"not_checked", at}`; `at` is the
  time of the last confirmation or the refusal, `null` for `not_checked`. Refused wins over confirmed; of several confirmed sign-ins
  the oldest confirmation counts.
- **AC-2**: The admin page shows it in words under the last sign-in. No provider address, subject or token appears.
- **AC-3**: A person refused through another linked sign-in lands on the sign-in page with a text that names the reason and what to do
  (`?error=provider_refused`); a client that does not know the reason shows its neutral text.

## Contract

`contracts/07_admin`, `contracts/11_http_api/api_v1_surface.md` (additive), `contracts/01_identity/account_admin_and_guard.md`.

## Tests

07 `listing` unit test, 11 admin and signin route tests, 01 `account_admin` query test, web `AdminPage` and `loginError` tests.

## Flagged concerns

| concern | policy/owner | status | severity |
|---------|--------------|--------|----------|
| none beyond AZ-4824 | - | - | - |
