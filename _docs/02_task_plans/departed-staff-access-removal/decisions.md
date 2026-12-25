# Design decisions: departed-staff-access-removal

## Asked

### D81: how the server learns that a person left, and what it does then

**Needs attention because**: it is an authentication change; too weak and a leaver stays in, too strict and everyone is signed out.
**Came up in**: queue item, "open points for the design"
**Decision**: the server asks the provider only at sign-in, then runs its own sessions (30-day refresh) and device tokens that never
expire. AC-21 says sessions keep working without internet, so "could not ask" may never end access.

**Evidence**: sign-in drops the provider's tokens (`provider/oidc.rs:92`, `provider/github.rs:155`); the same technique exists for
Google Drive import: sealed refresh token, rotation, `invalid_grant` told apart from an outage (`drive.rs:375`,
`provider/google_drive.rs:178`); disabling an account revokes sessions and devices (`accounts.rs:238`) and hides its shares
from other people (`06_sharing/src/members.rs:365`); the desktop app signs out on a 401 (`auth/session.rs:247`). Checks: AC-21, AC-19,
NFT-RES-24 step 1 ("no provider call needed").
**Not verified**: that Google refuses the token of a *suspended* (not deleted) Workspace user: no public statement found; the exact
answer of Entra ID for a disabled user (code AADSTS50057 exists, its pairing with a refresh is inferred); Authentik; the phone apps.

| | A: ask hourly, then end the sign-ins | B: ask hourly, then disable the account | C: the company system reports leavers (SCIM) | D: fresh sign-in every N days |
|---|---|---|---|---|
| Reversible | yes: a table and a job | yes | costly: a public API others depend on | yes |
| If it is wrong | a sign-in too many | a person locked out until an admin acts; their shares vanish | leaver stays in | leaver stays in up to N days |
| Standard | OAuth refresh, as in Drive import | the same | SCIM 2.0 | common practice |
| Critical resource | none named | none named | none named | none named |
| Automation | by itself; everyone signs in once after the upgrade | by itself; an admin undoes mistakes | set up per company; Entra needs P1 (Microsoft's page), cycle about 40 min | by itself; breaks AC-21 offline |

**Can Google tell us instead of being asked?** (the owner's question, 2026-12-25; Google's pages read that day)

- No websocket is offered. Google's notices are HTTPS calls to a public address of ours.
- Cross-Account Protection "does not currently send security events for Google Workspace" users
  (developers.google.com/identity/protocols/risc), so it does not help here.
- The Directory API can watch users (add, delete, update; developers.google.com/workspace/admin/directory/v1/guides/push). It needs
  access to the company's user directory, a subscription that ends and has no automatic renewal, and a public HTTPS address with a
  valid certificate. The page does not say that a suspension sends a notice, nor that notices are guaranteed.
- So a notice can only make removal faster; the check stays as the safety net. E = A plus these notices: more to build and to set up,
  Google only, and it can be added later without redoing A.
- Asking goes from our server to Google. Browsers and apps are not polled; they learn of the sign-out as today.

**Simplest alternative**: D; it loses because it interrupts everybody, desktops too, and stops working without internet.

| what is wrong | A | B |
|---|---|---|
| provider or internet down | nothing ends; removal is late | the same |
| token refused for another reason (password reset, expiry) | one sign-in too many | locked out until an admin acts |
| client id or issuer changed by the operator | must count as "not checked", or everyone is signed out | the same, everyone locked out |
| leaver has a second sign-in linked | refused too until the marked one signs in again | refused, account disabled |

**Recommendation**: A, decided by the least harm when the provider's answer means something else.
**Second opinion**: hourly refresh check, end the credentials, account stays active: agrees.
**Outcome**: asked 2026-12-25; the owner asked back: "is it possible to make it using websocket in order to not poll for that hourly?"; answer after the explanation: "let's be 1 in 6 hours": option A, checked every 6 hours, the interval a setting
**Flagged**: `revisit-security`, answered in `_docs/05_security/security_report_loop41_leavers.md`

### D82: which sign-in system comes first

GitHub accounts are personal: "left" can only mean "no longer in the GitHub organisation" (a setting and the `read:org` permission).
Whatever is chosen needs one real test with a removed and a suspended user.
**Second opinion**: not a design choice but a fact only the owner has.
**Outcome**: asked 2026-12-25, answer: "Google Workspace"

### D83: public links of a person who left

Links are found by their hash alone, whatever the owner's state (`06_sharing/src/lookup_repo.rs:38`). Under D81 A the account stays active,
so its links stay open until they expire (7 days by default) or are revoked.
**Second opinion**: named the question, gave no option ("decide on links explicitly").
**Recommendation**: leave them as they are: other people may depend on them, and an admin can still disable the account.
**Outcome**: asked 2026-12-25, answer: "Keep until they expire (Recommended)"
**Flagged**: `revisit-security`, answered in `_docs/05_security/security_report_loop41_leavers.md`

## Applied without asking

### D84: how an admin lets a refused person in again
A person who moves from Google to another linked sign-in would stay refused for ever. Reactivating an account in the admin page already
means "this person may come in", so it also clears the refusal. No new control. Undone by deactivating again.

### D85: which OpenID providers are checked by default
Google only (D82). Others often give a token that ends with the browser session, which would sign everybody out. The operator can turn it
on with `oidc_sign_in_check`. The server then asks for `offline_access`.
