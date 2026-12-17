# Code Review Report
**Batch**: AZ-4676, AZ-4677, AZ-4681 | **Date**: 2026-12-17 | **Verdict**: PASS

`revisit-security`: AZ-4681 decides when a member loses access. The cumulative review of batches 240-242 reads it again.

## Findings

| # | Severity | Category | Location | Finding | Outcome |
|---|----------|----------|----------|---------|---------|
| 1 | Low | Spec-Gap | `11_http_api/tests/it/harness/script.rs` | Seven writing routes of the media workers were not in the list that the tests use to see a change | fixed, and a test now fails for a route that is not in the list |
| 2 | Low | Style | `pages/files/share/PeopleSection.svelte` | At 375 px the names of the people with access were cut to two letters. Seen in a real browser | fixed: the controls move to a line of their own |
| 3 | Low | Maintainability | `02_tree/src/conflict.rs` | The search was told which number it had lost, although its next lookup finds that out | simplified |

## Checked
- **The end of a share**: the share's row is deleted and committed without waiting. After that the call takes the owner's account lock
  once. The only write that can have read the row before is the one that holds this lock, because `hold_for_write` takes the lock
  first and reads the row as it is then (read committed, a new statement after the wait). Every write that waits is refused.
- **When the wait fails** (30 s, or the server stops): the share has ended. The owner sees an error and a list without the person;
  the dialog reads the list again after every change. Repeating the call waits again, also when there is nothing to delete.
- **Deadlocks**: `end` and `grant` hold no row when they take the account lock. The account rows that `grant` locks are released by its
  first commit.
- **A role set to "can view"** behaves the same. A role set to "can edit" does not wait, since nothing is taken away.
- **The free number**: what is found is free and follows a taken one; the unique index still decides. The search ends in at most 68
  lookups, also in a folder made to mislead it. Names up to ` (9)` come out as before.
- **Access test**: each of the API's id parameters is tried with three ids: of an account without any share, of the account that shares one
  item with the caller, and a random one. The three answers are equal, and a refused call changes nothing.
- **The dialog**: names come from the server as text, never as markup. Nothing is kept on the page that the server did not confirm.
- **Simplicity**: no table, route, setting or job was added. `conflict_copy_name` got simpler: it no longer asks anyone.
