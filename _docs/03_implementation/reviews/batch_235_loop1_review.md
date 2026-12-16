# Code Review Report
**Batch**: AZ-4668, AZ-4671 | **Date**: 2026-12-16 | **Verdict**: PASS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | Medium (fixed) | Security | `02_tree/src/publish_repo.rs`, `insert_revision` | A member's save could write the owner's device data |

### Finding Details
**F1**: `client_meta` of a revision names the owner's device and the photo it backed up. The phone apps and the sync clients
read it. A member never sees it, but a save through a share stored whatever the member sent. It was not reachable yet: no
route calls `SharedTree::publish`. A revision with an author now stores none. Test:
`shared_commits::a_member_writes_no_device_data_of_the_owner`.

## Checked
- **The barrier on a save**: the file is checked after its row is locked and after the deleted folders above it were read. A
  shared folder the owner deletes in between is refused, not brought back. A new file's folder is checked under the owner's
  lock.
- **The author**: the member's account cannot go away during the save, because the share row is held. So a foreign key
  failure of the insert still means an unknown blob.
- **A conflict copy** keeps the author of the content it holds: the old revision moves, it is not written again.
- **The owner's own saves**: same port, same statements; only the insert has one more column, NULL.
- **Routes**: session only (a device token gets 403), the account comes from the session, request bodies are closed. The
  generated matrices cover every new operation: cross-origin writes, and another account's id against a random one.
- **An unknown person and an unknown item** both answer 404 `not_found`. The page cannot tell them apart; the list of
  names offers active users only.
- **Contracts**: `user_shares.md` 1.2.0, `tree_commit.md` 1.5.0 and `api_v1_surface.md` 1.16.0 agree with the code.

## Open for later tasks
- AZ-4670: `publish_error` of 03 answers `NotFound` and `Forbidden` as an internal error. Only a save through a share
  returns them, and no route starts one yet.
