# Code Review Report
**Batch**: AZ-4824, AZ-4825 | **Date**: 2026-12-25 | **Verdict**: PASS

An independent reviewer read the whole diff without running it: 1 High, 2 Medium, 6 Low.

## Findings
None open.

## Found and fixed during the review
| # | Severity | Category | Where | What |
|---|----------|----------|-------|------|
| 1 | High | Security | `sign_in_grant_repo.rs`, `login_code_repo.rs` | A phone login code made at the same moment as a refusal still gave a session. `exchange` now asks for a refusal under the account lock |
| 2 | Medium | Security | `sign_in_check.rs` | After a master key change the tokens stayed under the old key. Every confirmation now seals the token anew |
| 3 | Medium | Bug | `sign_in_grant_repo.rs` | Opposite lock orders could deadlock with an admin's action. The account row is now locked first everywhere |
| 4 | Low | Bug | `keep` | A sign-in without a new token could be ended by an older check. The old token is now removed |
| 5 | Low | Bug | `sign_in_check.rs` | A provider that answers with errors was asked once per person. One such answer now ends its cycle |
| 6 | Low | Spec-Gap | `UserRow.svelte` | On narrow screens the admin saw "Let back in" without the reason |
| 7 | Low | Spec-Gap | `provider_check.rs` | New tests: phone sign-in through another provider, sealing anew and row-level security, oldest confirmation and refusal in the list |
| 8 | Low | Maintainability | `account_repo.rs`, `checked.rs` | A comment above the wrong function, an unused test helper |

## Accepted
- A provider that replaces its token at each use can sign an innocent person out when an answer is lost. Google does not do this; the runbook says it for others.
- No test forces the race of finding 1 or the deadlock of finding 3; the lock order is stated at the top of `sign_in_grant_repo.rs`.
