# Code Review Report
**Batch**: AZ-4665, AZ-4666, AZ-4667, AZ-4669 | **Date**: 2026-12-16 | **Verdict**: PASS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | High (fixed) | Bug | `20_vault_service/src/service.rs`, `create_vault` | A member could delete or move a folder in the moment the owner made a vault in it |
| 2 | Medium (fixed) | Maintainability | `06_sharing/tests/sharing/user_shares.rs` | The test file had 528 lines |
| 3 | Low (fixed) | Style | `02_tree/src/reader_repo.rs`, `06_sharing/src/lifecycle.rs` | Two comments stood at the wrong item or read badly |

### Finding Details
**F1**: a member's delete or move checks that no vault lies below the folder, then changes it. Creating a vault took no
account lock, so a vault could appear between the check and the commit and go to the deleted items with the folder (against
AC-89). `create_vault` now takes the owner's account lock first, the lock every change through a share holds until its
commit. First, because the row of the new vault locks its folder: the other order could deadlock. Test:
`service_root_race::a_member_deleting_the_folder_above_makes_the_vault_create_wait_and_then_refuse`; it fails without the
lock.

## Checked
- **The barrier**: row-level security runs as the owner here and does not limit the member. Every call of `PgSharedTree`
  that names an item checks the reach in the transaction that reads or changes it, under the owner's lock for changes.
  `live_tops` is the one call without a scope: it takes pairs of owner and item, and only 06 calls it, with stored shares.
- **Where a scope comes from**: `SharedScope` has private fields, and a new CI gate (`check-db-gates.sh`, `shared-scope`)
  refuses a `from_share` outside `members.rs` and tests.
- **The table's policies**: a member sees and ends a share, and cannot create one or raise its role (test on PostgreSQL).
- **What the member is not told**: the parent of the shared item, `client_meta`, a vault, kept older revisions.
- **Ports**: 06 and 02 know each other through `contracts` only. 02 holds `ShareGuard`, 06 holds `SharedTree`; the guard has
  no ports, so the server can build both.
