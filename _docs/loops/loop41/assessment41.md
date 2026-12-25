# Feature assessment — loop 41

loop: 41
feature: departed-staff-access-removal
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-25
**Implement pass**: one batch, in the working tree on `4b4aa36f`
**Verdict**: COMPLETE — 11 covered / 1 out-of-scope / 0 gap-clear / 0 gap-unclear

Tests are in `01_identity/tests/provider_check.rs` unless named; code is in `sign_in_check.rs` and `sign_in_grant_repo.rs`.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | Anna is removed at Google: signed out everywhere at the next check | covered | AC-1; `a_refusal_ends_every_credential_...`; `refuse` |
| 2 | Anna is the last admin | covered | AC-2; same test |
| 3 | The internet is down for a day | covered | AC-3; `an_answer_other_than_a_refusal_...`, `a_provider_that_does_not_answer_...`; `check` |
| 4 | Anna also linked a private GitHub sign-in, web and phone | covered | AC-4; `a_refused_person_gets_in_through_no_other_...`, `..._no_phone_sign_in_...`; `admit`, `exchange` |
| 5 | Anna signs in while a check of the old token runs | covered | AC-6; `a_refusal_of_an_old_token_...`; `MARK_REFUSED` |
| 6 | The operator changes the Google client | covered | AC-7; `a_token_of_another_client_...`; `forget_unchecked` |
| 7 | People signed in before the upgrade | covered | AC-7; no row, so no check; `account_info` answers `NotChecked` |
| 8 | An admin wonders who is covered | covered | AZ-4825; `of_several_sign_ins_...`, `identity/admin.rs`, `AdminPage.test.ts` |
| 9 | An admin lets a refused person in again (new: a button, since the account is active and had none) | covered | D84; `AdminPage.test.ts`; `lift_refusals` |
| 10 | The master key is changed (new) | covered | `a_confirmed_token_is_sealed_anew_...`; `confirm` |
| 11 | A desktop is approved with a session that has just ended (new) | covered | `device_approval.rs`; `decide` |
| 12 | GitHub and Apple people are not checked | out-of-scope | D82, D85 |

### Not walked

- none
