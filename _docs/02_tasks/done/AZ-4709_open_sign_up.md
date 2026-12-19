# Open sign-up: an account on first sign-in, with a small quota and a cap

**Task**: AZ-4709_open_sign_up
**Name**: Open sign-up
**Description**: An unknown identity that signs in without an invite gets an account automatically, with a smaller quota, until the server holds a configured number of accounts
**Complexity**: 3 points
**Dependencies**: None
**Component**: 01 Identity, 07a Quota, contracts (account lifecycle hook), shared config
**Tracker**: AZ-4709

**Owns**: AC-23 (rewritten). Owner decision 2026-12-19: "the very registering process itself shouldn't be invite-only,
it should be done automatically"; of three options (allowlisted emails only, anyone with a small quota, anyone with the
normal quota) the owner chose **anyone, with a small quota**.

## Outcome
- A sign-in with no token by an identity the server does not know creates an account: role `user`, the
  `identities` row, every lifecycle hook, the mandatory `account_created` audit event (no `invite_id`,
  `origin = sign_up`).
- Its quota is `sign_up_quota` (default 5 GiB), stored as the account's own limit, so a later change of
  `default_quota` does not raise it; an admin can still change it. Invited accounts keep `default_quota`.
- Sign-up is refused (`InvitationRequired`, nothing written) while no account exists (the setup token stays the only
  way to the first admin), and once the server holds `sign_up_account_limit` accounts (default 50; 0 turns sign-up
  off, i.e. invite-only as before). Invites keep working past the cap.
- With `allowlist_emails` set, sign-up, like invite redemption, needs a verified address on the list.
- Two concurrent sign-ups of one identity create one account (unique identity key, as today).

## Excluded
- Admin approval queue, per-domain allowlists, a sign-up page or button in the web app (the sign-in page already
  works: the server now answers it with an account instead of "invitation required").
- An exact cap under concurrency: sign-ups that run at the same moment may pass the count together and exceed the
  cap by that number. Accepted: the cap protects the disk, not a contract.

## Design
- `AccountLifecycleHook` gains a provided method `initialize_signed_up` that defaults to `initialize`; 07a overrides
  it to insert the quota row with `limit_bytes = sign_up_quota`. No other implementer changes.
- 01 `register`: with no token, `registration_repo::sign_up` in the same system-scope transaction kind as redemption:
  refuse on zero accounts or count >= limit, insert account (role `user`) and identity, run the hooks'
  `initialize_signed_up`, write `account_created`.
- Config: `sign_up_quota` (Size, default 5GiB) next to `default_quota`; `sign_up_account_limit` (Count, default 50)
  next to `allowlist_emails`.

## Acceptance checks
- AC-1: a new identity with no token and at least one existing account gets an active `user` account whose quota
  limit is `sign_up_quota`.
- AC-2: on an empty database the same sign-in creates nothing.
- AC-3: with `sign_up_account_limit` accounts present, or with the limit 0, the sign-in creates nothing; an invite
  still creates an account.
- AC-4: with an allowlist set, an address not on it creates nothing.

## Unit tests
Core logic only (owner 2026-12-02): the refusal rules of `sign_up` (zero accounts, at/over the cap, limit 0, allowlist)
in 01's existing registration tests, and 07a's `initialize_signed_up` writing the limit.
