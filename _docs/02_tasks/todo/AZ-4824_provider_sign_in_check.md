---
loop: 41
branch: dev
---
# A person removed at the sign-in provider is signed out

**Task**: AZ-4824_provider_sign_in_check
**Description**: The server asks the provider every 6 hours whether each person's sign-in is still valid; a refusal ends their sign-ins
**Complexity**: 5 points
**Dependencies**: AZ-4722 (sealed Google token), AZ-3691
**Component**: 01 identity, 12 operator_cli (wiring), shared config
**Tracker**: AZ-4824
**Epic**: AZ-3646

## Problem

After sign-in the server never asks the provider again. Someone who left the company keeps web, phone and desktop access
until an admin remembers them.

## Outcome

Access ends without anyone acting on the server. Decisions D81 (ask, end sign-ins, account stays), D82 (Google Workspace first),
D83 (public links stay until they expire): `_docs/02_task_plans/departed-staff-access-removal/decisions.md`.

## Acceptance Criteria

- **AC-1**: Given a person who signed in through a checked provider, when the provider refuses their sign-in (`invalid_grant`), then
  within `sign_in_check_interval` (default 6 h) plus one janitor interval (default 5 min) every web and phone session, every desktop
  token, every approved device request not yet collected and every unused phone login code of the account has ended.
- **AC-2**: The account stays active; its files, shares and public links are unchanged. This holds for the last admin too.
- **AC-3**: Provider unreachable, timeout, 5xx, wrong client secret or any other answer than `invalid_grant`: nothing ends, and the
  check is tried again after 15 minutes. A provider that does not answer, or answers with an error, is asked once per cycle.
- **AC-4**: While a person's sign-in is refused, no session starts through another sign-in linked to the same account, also not one
  that was already under way. Signing in again through the refused one lifts it. So does an admin who reactivates the account.
- **AC-5**: The provider's token is stored only sealed by the master key and is in no log, error or debug text. A token the provider
  replaces is stored before anything else happens.
- **AC-6**: An answer about an old token changes nothing once the person has signed in again. Two checks never use one token at once.
- **AC-7**: A changed issuer or client id, or a retired master key, makes a person "not checked"; nobody is signed out by it.
- **AC-8**: On by default for Google only. `oidc_sign_in_check = on|off` overrides it for the configured OpenID provider. GitHub and
  Apple sign-ins are not checked.
- **AC-9**: Erasing an account, `admin reset` and a re-bind remove the stored token.

## Excluded

GitHub organisation membership; notices pushed by Google; SCIM; revoking the token at the provider.

## Contract

`contracts/01_identity/provider_sign_in_check.md` 1.0.0 (new). ADR-008 amended. `data_model.md`: table `provider_sign_in_grants`.

## Tests

| AC | test |
|----|------|
| 1, 2, 9 | `tests/provider_check.rs`: refusal ends all four kinds of credential, account active; erase and reset |
| 3, 6 | same file: unavailable, wrong secret, newer sign-in during a check, two concurrent cycles |
| 4 | same file: second linked sign-in refused, lifted by the first, lifted by reactivation |
| 5, 7, 8 | same file: rotation, sealed bytes, changed client id, unopenable token; config unit tests |

## Flagged concerns

| concern | policy/owner | status | severity |
|---------|--------------|--------|----------|
| Authentication change | second opinion taken (D81); `revisit-security`; security_report_loop41_leavers.md | done | High |
| Whether Google refuses the token of a *suspended* person is not stated publicly | needs a Workspace test user, OPERATOR_TODO N30 | open | High |
| A Google app in "Testing" status gets tokens that expire after 7 days: everyone would sign in weekly | runbook: publish the app or make it internal | accepted-risk | Medium |
| Disconnecting Google Drive import may end the grant of the same Cloud project: one extra sign-in | documented | accepted-risk | Low |
