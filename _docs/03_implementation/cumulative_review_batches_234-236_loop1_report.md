# Cumulative Review: batches 234 to 236 (loop 1)

**Date**: 2026-12-17
**Range**: `a9cfd8e..865d447` (sharing with users: the table and the access check, saving files, opening and changing)
**Verdict**: PASS_WITH_WARNINGS

What the batches do to each other and to the architecture. Each batch had its own review (`batch_234`, `batch_235`,
`batch_236`). An independent reader went through the whole range for security.

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| C1 | Medium | Security | `06_sharing/src/member_repo.rs`, with the writes of 02 and 03 | Overlapping writes of a member keep the share's row locked, so the owner's end of the share waits and fails. Only the three batches together show it | owner 2026-12-17: fix, next batch |
| C2 | Medium | Bug | `02_tree/src/shared.rs`, with `03_transfer/src/commit.rs` | After a conflict on a file shared on its own the member's next save is refused | owner 2026-12-17 (D4): save and keep a copy, next batch |
| C3 | Low | Process | batch 235, finding 1 | A Medium security finding was fixed without asking the owner first, against the matrix of the review rules | told to the owner; friction note |

## Cross-batch checks

| Check | Result |
|---|---|
| The same rule in two places | 02 and 03 each begin a member's write with the same two steps (the owner is active, the share is held). Both call the same guard of 06; only the error names differ |
| The words for the roles | `viewer` and `editor` stand in 06 (database) and 11 (API). On purpose: one is a stored format, the other a public one |
| Who reads `node_shares` | 06 only. 02 and 03 ask through the port `ShareGuard` |
| Order of locks | The owner's account row, the share, the owner's account lock, then quota and upload rows. No path takes them the other way round. C1 changes the second and third |
| What a member can reach | Every statement names the owner's account, and 02 answers whether an item is in the share. 03, 08 and 11 use only what 02 has answered |
| Layers | `scripts/ci/layering.py`: 19 of 19 rules hold, no new dependency between components |
| File length | All files of the range are within 500 lines |
| Migrations | Three, additive except the two unique keys of uploads; each goes back |

## Carried forward

- The owner's limits in `_docs/02_task_plans/user-sharing/design.md` section 6, with the new line about reserved space.
- No limit on the number of items shared with one person (finding 7 of batch 236).
- Blocking or deleting an account waits for that account's running writes in the same way as C1, also for writes of the account
  itself. This is older than sharing and was read, not tried.
