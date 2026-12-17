# Cumulative Review: batches 237 to 239 (loop 1)

**Date**: 2026-12-17
**Range**: `865d447..e67a5512` (sharing with users: uploads, the end of a share, late saves, live updates of an open folder)
**Verdict**: PASS_WITH_WARNINGS

What the batches do to each other and to the architecture. Each batch had its own review (`batch_237`, `batch_238`,
`batch_239`). An independent reader went through the whole range for security and correctness.

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| C1 | High | Security | `06_sharing/src/members.rs`, with `02_tree/src/conflict.rs` | The owner's end of a share waits in one queue with the member's writes and gives up after 30 s. One commit of 500 files with one name takes 84 s (measured), so an editor can keep the share alive | owner 2026-12-17 (D5): end first, then wait. AZ-4681, next batch |
| C2 | Medium | Bug | `02_tree/src/folder_watch.rs` | A folder that becomes a vault stays on the open page | fixed in batch 239 |
| C3 | Medium | Bug | `11_http_api/src/realtime/shared.rs` | One look has no bound in rows and time | fixed in batch 239; the slow client has no test of its own |
| C4 | Low | Bug | `02_tree/src/shared_repo.rs` | An item added and deleted between two looks can stay on the page | fixed in batch 239. One that was moved away in that time stays until the folder is opened again: naming it would be news of a private item (rule 10) |
| C5 | Low | Performance | `11_http_api/src/realtime` | `OpenShared` costs a client nothing and the server a read of the folder | open: the server answers one at a time per socket, and the channel has no limit on inbound frames in general |
| C6 | Low | Security | `03_transfer/src/stage.rs` | An editor can find out the owner's free storage by trying sizes | owner 2026-12-17 (D6): accepted, written down |
| C7 | Low | Maintainability | `03_transfer/src/{upload,stage,put_block}.rs` | The log line of a refused upload names only the owner | AZ-4681, next batch |

The reader found no way to read outside the shared item and no write that commits after `end` has returned.

## Cross-batch checks

| Check | Result |
|---|---|
| The same rule in two places | Every write of a member starts with the same guard of 06 (`hold_for_write`), in 02 and in 03. The live folder asks 02 for the reach and has no rule of its own |
| Order of locks | The owner's account row, the owner's account lock, then quota and upload rows. C1 takes the share's row out of this order |
| What a member can reach | Uploads and commits use only ids that 02 has answered; the live folder names an item only when it lies in the open folder or was held by the page |
| Layers | `scripts/ci/layering.py`: all rules hold, no new dependency between components |
| File length | All files of the range are within 500 lines |
| Migrations | None in this range |

## Carried forward

- A person can occupy all database connections with requests that wait for a lock; the API has no general limit per person.
  Older than sharing.
  Backlog: `_docs/02_tasks/backlog/waiting-requests-per-person.md`.
- Space reserved by a former member's uploads stays up to 24 hours; no limit on the number of items shared with one person.
- Blocking or deleting an account waits for that account's running writes. Older than sharing.
