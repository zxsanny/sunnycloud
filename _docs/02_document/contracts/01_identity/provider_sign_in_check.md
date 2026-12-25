# Contract: the check of a sign-in with its provider

**Component**: 01_identity
**Producer task**: AZ-4824 (the check), AZ-4825 (what admins and a refused person see)
**Consumer tasks**: 07 `AdminService::list_users`, 11 sign-in callback and `GET /admin/users`, 12 scheduler
**Version**: 1.0.0
**Status**: accepted (owner decisions D81 to D85)
**Last Updated**: 2026-12-25

## Purpose

A person removed at the company's sign-in provider loses access to this server without an admin. The server asks the provider
regularly whether each sign-in is still valid.

## Shape

| Name | Signature (behavioural) | Notes |
|------|-------------------------|-------|
| `IdentitySignInChecks` (`Janitor`, name `sign_in_check`) | `run_cycle(now)`; runs every `identity_janitor_interval` (5 min) and asks about who is due | at most 60 s of new checks per cycle |
| `IdentitySignIn::with_sign_in_checks(config, SecretSealer)` | a completed sign-in or link keeps the provider's refresh token, sealed | composition root only |
| `AccountInfo.sign_in_check` | `NotChecked`, `Confirmed(at)`, `Refused(at)` | a refusal wins; of several confirmed sign-ins the oldest counts |
| `SignInError::ProviderRefused` | a sign-in through another linked identity while one is refused | 11 redirects with `error=provider_refused` |

Settings: `sign_in_check_interval` (6 h; 1 min to 7 d), `oidc_sign_in_check` (`on` or `off`; unset: only when `oidc_issuer` is Google).

## Invariants

- Only the provider's answer `invalid_grant` is a refusal. A timeout, a network failure, a 5xx, any other OAuth error, or a token
  this server cannot open ends nothing (AC-21).
- A refusal ends the account's sessions, device tokens and approved device grants, a login code gives no session while it stands, and the server writes one `session_revoked`
  audit event with the reason `provider_refused`, in one transaction. The account stays `active`: its files, shares and public
  links stay (D83), and the last-admin rule is not involved.
- A refusal applies only to the token that was asked about. A sign-in completed meanwhile is untouched.
- While one identity of an account is refused, no other identity of it starts a session. It ends when the refused identity signs in
  again, or an admin sets the account `active` (D84).
- A check without a usable answer is repeated after 15 min and ends the cycle for that provider.
- A sign-in that brings no refresh token leaves the person `NotChecked`: the answer to an older token never ends it.
- With a provider that replaces the token at each use, an answer lost on the way can end the sign-in at the next check. Google keeps the token.
- The refresh token is stored only sealed by the master key, bound to its identity, and only for a checked provider. It appears in
  no log, answer or audit event. Each confirmation seals the token anew (or the one that replaced it), so after a master key change every token is under the new key within one interval.
- A person who signed in before this version, or through GitHub or Apple, is `NotChecked` and is not signed out.

## Test Cases

`01_identity/tests/provider_check.rs`, `01_identity/tests/device_approval.rs` (an ended session approves no desktop).

## Change Log

| Version | Date | Change | Author |
|---------|------|--------|--------|
| 1.0.0 | 2026-12-25 | Initial contract | AZ-4824, AZ-4825 |
