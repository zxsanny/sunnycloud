# Security report — loop 41: leavers lose access (AZ-4824, AZ-4825)

**Date**: 2026-12-25 | **Scope**: the diff of both tasks, read by the author and by an independent reviewer | **Verdict**: PASS_WITH_WARNINGS

| # | Severity | What | State |
|---|----------|------|-------|
| 1 | High | A phone sign-in through a second provider that ran at the same moment as a refusal kept its login code; the session it gave was never checked again | fixed: a code gives no session while a refusal stands; test |
| 2 | Medium | After a master key change the kept tokens stayed under the old key, and removing that key ended all checking silently | fixed: every confirmation seals the token anew; test; runbook |
| 3 | Medium | "Let back in", admin reset and re-bind took their locks in the opposite order to a sign-in and to a refusal, so one could fail with a deadlock | fixed: the account first, everywhere |
| 4 | Low | A sign-in without a new token could be ended by the answer to the old one | fixed: the old token goes |
| 5 | Low | During an outage that answers with errors, everybody due was asked instead of one person | fixed |
| 6 | Low | With a provider that replaces its token at each use, a lost answer can sign an innocent person out | accepted, in the runbook; Google keeps its token |
| 7 | Open | Google does not document that a *suspended* person's token is refused (a deleted one's is) | N30: a real test person |

## Checked
- The provider's token is stored only sealed, bound to its identity, and has no path into logs, errors, answers or audit events.
- Only `invalid_grant` ends anything. A wrong client secret, a new client id, an outage and the upgrade sign nobody out.
- Web sign-in, session renewal, desktop approval and polling, linking, sign-up and invites all pass the same admission step.
- Another account's scope sees no row (row-level security, tested). Erasing an account and an admin reset remove the token.
- No transaction is open while the provider is asked. No new dependency and no new outbound address.
