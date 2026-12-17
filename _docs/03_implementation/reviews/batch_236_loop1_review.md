# Code Review Report
**Batch**: AZ-4670, AZ-4672 | **Date**: 2026-12-16 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | Low (documented) | Security | `11_http_api/src/registry/shared_files/handlers.rs`, `serve_revision` | A started download outlives the share |
| 2 | Medium (owner 2026-12-17: fix) | Security | `06_sharing/src/member_repo.rs:29`, `:35`; `06_sharing/src/members.rs`, `end`, `grant` | An editor who writes without a pause can hold off the end of the share |
| 3 | Medium (owner 2026-12-17: save and keep a copy) | Bug | `02_tree/src/conflict.rs:133`; `02_tree/src/shared.rs`, `file_to_save`; `03_transfer/src/shortcut.rs` | After a conflict on a file shared on its own, the member cannot save |
| 4 | Low (documented) | Bug | `03_transfer/src/reaper.rs`, `resume.rs` | Space reserved by a former member counts against the owner for up to 24 hours |
| 5 | Low (documented) | Security | `11_http_api/src/registry/tree/wire.rs:60` | The change number shows how much the owner changes |
| 6 | Low (documented) | Security | `02_tree/src/service.rs:100`, `02_tree/src/publish_file.rs:63` | An editor can guess the name of a hidden vault |
| 7 | Low (open) | Security | `06_sharing/src/member_repo.rs:21` | No limit on the number of items shared with one person |

### Finding Details
**F1**: the share is opened and the file is checked when a request starts. A download that is already running ends by itself,
also when the owner stops the share meanwhile. The next request is refused. The personal routes and public links behave the
same way. `user_shares.md` says so now.

Findings 2 to 7 come from an independent read of all the sharing code (batches 234 to 236). It found no way to read or change
anything outside a share. Each finding was checked in the code afterwards.

**F2**: every write of a member locks the share's row in shared mode and then waits for the owner's account lock.
PostgreSQL lets new shared locks pass a waiting `DELETE`, so overlapping writes keep the row locked. The owner's call to end
the share, or to make it view only, then waits until the statement limit of 30 seconds and fails. Tried with the same two
locks on a scratch database, 10 writers: the `DELETE` got no turn within its limit of 8 seconds; with a common lock taken
first it took 0.6 seconds. Proposed fix: `hold_for_write`, `end` and `grant` take the owner's account lock before the share's
row, so that the owner's call waits for its turn in the queue. The code is in `dev` since batch 235. A security finding is
the owner's decision.

**F3**: the owner saves over an older version, so the member's version moves to a copy beside the file, outside the share. The
member's next save names that version, which is no longer in the share, and is refused with "parent not found". No content is
lost. The contract names the copy but not this consequence, so the fix is a decision (D4 in
`_docs/02_task_plans/user-sharing/decisions.md`). The answer to a save that makes such a copy also names the copy's id, which
is outside the share; the id opens nothing. Neither can be reached before the upload routes exist (AZ-4673).

**F4**: `design.md` section 4 and rule 6 of 03 settle that a started upload expires as usual. The effect was not written down:
the owner cannot end such an upload, and until it expires the owner's own uploads can be refused for lack of space. It is in
`design.md` section 6 now.

**F5, F6**: both are in rule 9 of 02 in `user_shares.md` now.

**F7**: anybody signed in can share any number of items with a person, who then has a long list. Accounts exist by invitation
only. Goes to the owner together with F2.

## Checked
- **What a member can open** (AZ-4672, marked `revisit-security`): every handler opens the share again from the database.
  02 answers what the share reaches. 03 and 08 run with the owner's account, so they get only the file or revision that 02
  has just answered, never an id of the request. Old revisions stay closed, for an administrator too.
- **Order**: the request is read before the share is opened, so a malformed one reaches no service.
- **Session only**: a device token gets 403 from all 14 routes. The generated matrices cover each of them: cross-origin
  writes, and another account's id against a random one.
- **Whose upload it is** (AZ-4670): each statement that finds or counts uploads, staged files or results for a caller names
  the sender. The progress in memory is checked the same way. The reaper and the account erase take the rows of everybody in
  the account.
- **No hint about other files**: a start through a share is answered "nothing to send" only for the shared file it names, or
  for the person's own finished upload.
- **The end of a share**: start, staged file, abort, saved progress and commit first hold the share row. Blocks between two
  saves of the progress are accepted; they change no file, and the commit is refused.
- **The migration**: two unique keys are replaced, with NULL as the owner. Existing rows keep NULL. Going back gives the
  open uploads of members a key of their own, so the reaper still releases their storage, and deletes the members' batch
  results.
- **Contracts**: `user_shares.md` 1.3.0, `upload_service.md` 1.11.0, `commit_service.md` 1.8.0 and `api_v1_surface.md`
  1.17.0 agree with the code.

## Open for later tasks
- AZ-4673: `PgSharedUploads` has no routes and is not wired yet.
