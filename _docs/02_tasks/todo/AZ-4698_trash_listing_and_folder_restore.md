# Trash listing and whole-folder restore (server)

**Task**: AZ-4698_trash_listing_and_folder_restore
**Name**: Trash listing and restore
**Description**: A user lists what they deleted within the retention period and restores it whole, with the same node ids
**Complexity**: 8 points
**Dependencies**: None
**Component**: 02 Tree, 11 HTTP API, shared config
**Tracker**: AZ-4698
**Epic**: AZ-4697 (E-35)

**Owns**: AC-90, AC-91. Design: `_docs/02_document/adr/008_user-trash.md` decisions 1 to 4.

## Outcome
- `retention` defaults to 30 days (range 0 to 90 unchanged); 0 means no trash.
- The cascade marks a deleted folder's descendants with the folder's own `deleted_at`.
- A listing of the account's trash: deleted nodes whose parent is live or has another `deleted_at`, deleted within
  `retention`, newest first, paged; a vault root without any name from inside it.
- Restore of one trash item: the node and every descendant with the same `deleted_at` come back with the same ids, their
  blobs leave the collection queue, their bytes count again (refused over quota, nothing changes), each revived node gets
  a feed position. A taken name gets a conflict-copy name; a deleted parent puts the item in the root `Restored` folder.
- A restore past the edge of the window, or of a blob the sweeper already took, is refused and changes nothing.
- REST under `/api/v1/trash` (list, restore); OpenAPI and web types regenerated.

## Excluded
Delete forever (AZ-4699), any client screen (AZ-4700), version history.

## Tests (core logic only)
Restore of a folder with nested content brings back exactly the items deleted with it; a child deleted earlier on its own
stays in the trash; over-quota restore refused; name collision; deleted parent; window edge.
