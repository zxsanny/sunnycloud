# Feature assessment — loop 42

loop: 42
feature: admin-panel-and-activity-log
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-25
**Implement pass**: one batch, in the working tree on `45997446`
**Verdict**: COMPLETE — 13 covered / 2 out-of-scope / 0 gap-clear / 0 gap-unclear

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | An admin opens Activity: newest first, sentences, names | covered | walk 1; `activity.test.ts` |
| 2 | A person who is no admin asks for it | covered | `only_an_admin_session_reads_it`; walk 3 |
| 3 | Anna shares with Boris: both names, no file name | covered | `an_entry_names_the_people_and_never_says_which_file_or_link` |
| 4 | Boris is deleted later: "Deleted person" | covered | same test; `activity.test.ts` |
| 5 | Somebody guesses a link's password | covered | same tests: the limit and the address |
| 6 | New events arrive while page 2 is read | covered | `the_pages_repeat_and_miss_nothing_while_new_entries_arrive` |
| 7 | The operator restores, imports, re-keys on the command line | covered | the three `*_commands.rs` tests |
| 8 | An event the page does not know | covered | `activity.test.ts` |
| 9 | Alice deletes Bob, typing the name | covered | walk 4, 5; `AdminPage.activity.test.ts` |
| 10 | The last admin, or oneself | covered | `deletion_request.rs`; no button on the own row |
| 13 | Boris leaves a share himself (new) | covered | named twice; `activity.rs`, `activity.test.ts` |
| 14 | The log entry of a finished command fails (new) | covered | `a_command_whose_activity_entry_fails_...` |
| 15 | A person disconnects a computer (new) | covered | `device_manage.rs` |
| 11 | A person's own uploads and edits | out-of-scope | D86 |
| 12 | A wrong vault password | out-of-scope | not among what the owner chose (D86) |

### Not walked

- none
