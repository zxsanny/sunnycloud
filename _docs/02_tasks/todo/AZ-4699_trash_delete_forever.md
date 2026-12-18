# Delete forever and empty the trash (server)

**Task**: AZ-4699_trash_delete_forever
**Name**: Delete forever
**Description**: A user removes a trash item, or the whole trash, for good; for the vault this frees the slot for a new vault
**Complexity**: 5 points
**Dependencies**: AZ-4698_trash_listing_and_folder_restore
**Component**: 02 Tree, 04 Blobstore, 06 Sharing, 20 Vault Service, 11 HTTP API
**Tracker**: AZ-4699
**Epic**: AZ-4697 (E-35)

**Owns**: AC-92. Design: ADR-008 decision 5.

## Outcome
- An `erased` mark on the item and what was deleted with it: not listed, not restorable.
- Their blobs are due at once (`Due::Now`); share links and member shares on them end at once.
- On a vault root the `vaults` row is removed in the same transaction; a new vault can be created right after.
- Rows still wait for the tombstone horizon, so feed guarantees are unchanged.
- REST: delete one trash item, empty the trash.

## Excluded
Client screens (AZ-4700).
