# Contract: tree-service (TreeService behaviour)

**Component**: 02_tree
**Producer task**: E-13/c04 — `_docs/02_tasks/todo/B03-04_tree_folder_mutations.md` (contributor: E-13/c12 `B03-12_tree_revision_lookups.md` for `resolve_path` and `find_revisions`); keys assigned at Step 4
**Consumer tasks**: E-13/c09, E-13/c11 (this batch); E-21/c13 (11 handlers), E-22/c10 (`admin restore`), resolved at Step 4
**Version**: 1.8.0
**Status**: draft (frozen when the producer task passes review)
**Last Updated**: 2026-12-16

## Purpose

Folder create, rename, move and delete, plus the path and device queries, as used by 11's node routes and 12's CLI. Signatures live in `contracts` part 2 (`_docs/02_document/contracts/contracts/part2_tree_transfer_feed.md`); this file freezes the behaviour.

## Shape

Signatures: part 2 § 02 tree (`TreeService`). Behaviour per method:

| Method | Behaviour | Errors |
|---|---|---|
| `create_folder(account, parent, name)` | Name rules of helper 06; unique per folder by `name_key`; case-preserving; the folder copies the parent's vault membership (`vault_id`) read under the parent lock, and inside a vault the name must have the form of an encrypted one (v1.2, § Encrypted entries) | `NameInvalid(reason)`, `NameConflict`, `ParentDeleted`, `NotFound` (missing or foreign parent), `NotAFolder`, `VaultEntryNotEncrypted` (v1.2) |
| `update_node(account, id, name?, parent?)` | Rename and move; no `base_revision`; case-only rename keeps the id; a move takes the account advisory lock and runs the cycle check (depth about 30); v1.2 (E-30/c01): a move is allowed only to a folder of the node's own vault membership or of the folder it leaves (inside one vault, or outside every vault; a vault root moves with its vault between folders outside every vault), else `VaultBoundary`; a move changes only parent and name, so a vault file's revisions, `client_meta` and blobs stay (AC-60) ; a new name inside a vault must have the form of an encrypted one (the vault root's own name need not) | adds `Cycle`, `VaultBoundary`, `IsRoot`, `VaultEntryNotEncrypted` (v1.2) |
| `delete_node(account, id, base_revision?)` | Files: stale base refused with the current revision; tombstoned node: success (idempotent); folders: one tombstone plus `cascade_pending`, descendants marked later | `EditedSince{current_revision}`, `IsRoot`, `NotFound` |
| `resolve_path(account, path)` | Node id of the live node at the root-relative path (`a/b.txt`, case-folded by `name_key`); every folder on the way must be live; `..`, empty, `.` segments, a leading or trailing `/` never resolve; a tombstoned last part is `NotFound` through the port. Inherent `PgTreeService::resolve_path_with_state` returns `(id, NodeState)`, the live node else the most recently tombstoned one (owner decision 2026-11-13, for restore) | `NotFound` |
| `find_revisions(account, client_device, page)` | Revisions whose `client_meta.device` matches (`None`: every revision of the account), offset paged in revision id order through the port's `Page{offset, limit}`; limit 0 gives `MAX_REVISION_PAGE` (1000), a larger limit is cut to it; reads `revisions_client_device_idx` | `InvalidCursor` (offset beyond `i64::MAX`) |

Stable codes (helper 02): `name_conflict` 409, `invalid_name` 422, `cycle` 409, `vault_boundary` 409 (v1.2), `vault_entry_not_encrypted` 422 (v1.2), `edited_since` 409, `parent_deleted` 410, `parent_not_found` 404, `not_a_folder` 422, `invalid_cursor` 422, `not_found` 404.

## Encrypted entries (v1.2, AZ-4662; owner decisions D54 and D73)

Under a vault root the server takes only entries that have the form of encrypted ones, so that a client that knows nothing of vaults cannot put a readable file or name there:

- A name given by a client (new folder, new file, rename) is 1,444 base64url characters, or 216 from a client older than AZ-4779 (`sc_names::is_sealed_name`; `vault_format.md`, Encrypted names). Names the server makes itself, a conflict copy or a restore, are such a name plus the server's suffix and pass.
- Outside a vault, and for the vault root itself, the long form is `NameInvalid` like every name above 255 bytes.
- A revision's `client_meta` is one JSON object with the one key `vault_envelope`, a string of 160 base64url characters.
- Anything else is `VaultEntryNotEncrypted` and nothing is written. A move inside a vault keeps the name and is not checked.

The server has no key and checks the form only: a client that sends that many characters of nonsense harms its own vault and nobody else's.

## Invariants

- Each mutation is its own short transaction: `AccountGuard::ensure_active` first, writes, `FeedStamp::stamp` last, COMMIT, then `FeedNotifier::notify`.
- Every success advances the account feed by exactly one; every failure consumes no seq.
- Names never collide case-insensitively in one folder (AC-42); the unique index decides, never a server error.
- Nothing is created under a folder whose tombstone committed first.
- `create_folder` and `delete_node` do not take the account advisory lock; a move does.
- A foreign id behaves like a random id (AC-59).

## Non-Goals

- Not covered: file creation and content changes (`tree_commit.md`); restore of a revision (`TreeRestore`, CLI only).

## User trash (`TreeTrash`, ADR-008)

- `PgTreeRestore` implements `TreeTrash`. An item is a deleted node whose folder is live or has another `deleted_at`, deleted within the blob `retention`, outside a vault unless it is the vault root. The cascade gives a folder's descendants the folder's own `deleted_at`, so what was deleted with a folder is not an item.
- `list_trash`: newest first by `(deleted_at, id)`, key `<micros>_<id>`; `restorable_until = deleted_at + retention`.
- `restore_from_trash`: one account-scope transaction under the account advisory lock. It revives the item and everything with its `deleted_at`, under the same ids; reinstates every file's blob (a collected one is `ContentGone`); reserves the bytes against the quota (`QuotaExceeded`), then books them as used; places the item in its folder, or in the root folder `Restored` when that folder is deleted, under a conflict-copy name when its own is taken; stamps every revived node. Any refusal changes nothing.
- `erase_from_trash` (AZ-4699): same lock and item rule. Every revision blob of the item and what was deleted with it that still waits in `blob_gc` becomes `Due::Now`; the nodes get `erased = true` (never listed or restorable again; the rows wait for `tombstone_horizon` like any tombstone, nothing is stamped); then every `ErasedNodesHook` runs in the same transaction (06 deletes member shares and links on the nodes, 20 deletes the vault whose root is among them). The cascade copies the folder's `erased` mark and makes the content of an erased folder's children due at once.
- The operator restore (`TreeRestore::restore_revision`) answers `NotFound` for an erased node (ADR-008 decision 7).
- `empty_trash`: erases page after page of 100, one transaction per item; an item gone meanwhile is skipped; the number erased.

## Earlier versions (`FileVersions`, ADR-026, AZ-4792)

- `PgTreeRestore` implements `FileVersions`. The caller is `VersionCaller::Owner(account)` or `Member(SharedScope)`; a member needs the right to edit, checked again inside the transaction (`Forbidden`).
- An earlier version is a superseded revision of a live file whose blob waits in `blob_gc` with `due_at` in the future. `kept_until` is that `due_at`.
- `list_versions`: the current version, then the earlier ones newest first, by page. `author` is empty for the owner of the tree.
- `get_version`: the current or an earlier version of this file; anything else is `NotFound`.
- `restore_version`: one transaction under the account advisory lock. The blob leaves the queue, the revision becomes current, and the one it replaces is queued for the whole retention. Only growth is booked against the quota (`QuotaExceeded`). The node is stamped once. `ContentGone` when the content was collected meanwhile. Any refusal changes nothing. The current version restored is a success without a change.

## Versioning Rules

- **Breaking changes** (an error removed or renamed, idempotency dropped, a lock added to delete) require a new major version and a `contracts` change task in E-13.
- **Non-breaking additions** (new optional query filter) require a minor version bump.

## Test Cases

| Case | Input | Expected | Notes |
|------|-------|----------|-------|
| case-collision | `Docs` then `docs` | `NameConflict` | IT-02-1 |
| case-rename | `f.txt` to `F.TXT` | same id, new spelling | IT-02-3 |
| stale-delete | delete with base r1 when current is r2 | `EditedSince{r2}` | IT-02-4 |
| idempotent-delete | delete twice with the current base | `()` both times, one stamp | IT-02-4 |
| traversal-path | `resolve_path("../x")` | `NotFound` | ST-02-3 |

## Open items

- G-1: whether NFC and NFD spellings are one name (E-13/c01, owner).
- Resolved 2026-11-13 (owner): `resolve_path` finds a tombstoned last part for restore through `resolve_path_with_state`; several tombstones on one path: the most recent `deleted_at`, then `id DESC`. If a caller outside 02 needs the state, the port changes to `resolve_path -> (Uuid, NodeState)`.
- Resolved 2026-11-14 (owner, AZ-3715): `TreeRestore::restore_revision` (`PgTreeRestore`) resolves a path itself, every part being the live child of that name else its most recently tombstoned one (`deleted_at DESC, id DESC`), so a file under a deleted folder is reachable; `resolve_path` and `resolve_path_with_state` keep their live-folder rule. `FileMissing` and the reinstate refusal come from `BlobRegistry::reinstate_in_tx` (`ReinstateOutcome::FileMissing`, `ReinstateOutcome::BeyondRetention` for a removed `blobs` row); an `at` before `now - retention` is `BeyondRetention` without a transaction. Conflict-copy names of a restore carry no device label (`report (conflict copy YYYY-MM-DD HH-MM).txt`).
- Keyset paging for `find_revisions` (AZ-3716 AC-2) needs a `contracts` change (`after: Option<Uuid>`, `limit`, answer with `next`); until then the port pages by offset.

## Change Log

| Version | Date | Change | Author |
|---------|------|--------|--------|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B03) |
| 1.1.0 | 2026-11-13 | `resolve_path` rules and `resolve_path_with_state`; `find_revisions` offset paging; `TreeService` implemented by `PgTreeService` | AZ-3716 |
| 1.2.0 | 2026-11-14 | Path rule and refusal sources of the operator restore (`PgTreeRestore`) | AZ-3715 |
| 1.3.0 | 2026-11-17 | `TreeRestore::preview_restore`: the restore transaction always rolled back (additive) | AZ-3796 |
| 1.3.0 | 2026-11-14 | v1.2 vault membership: `create_folder` copies the parent's `vault_id`; a move across the vault boundary is `VaultBoundary` (409 `vault_boundary`); `VaultRoots::claim_root` on `PgTreeService` (part 2) | AZ-3927 |
| 1.4.0 | 2026-12-16 | v1.2: entries of a vault must have the form of encrypted ones, `VaultEntryNotEncrypted` (422 `vault_entry_not_encrypted`) from `create_folder` and `update_node` | AZ-4662 |
| 1.5.0 | 2026-12-18 | `TreeTrash` (list, restore whole); the cascade copies the folder's `deleted_at` | AZ-4698 |
| 1.6.0 | 2026-12-18 | `erase_from_trash`, `empty_trash`, `ErasedNodesHook`; `nodes.erased` | AZ-4699 |
| 1.7.0 | 2026-12-23 | An entry of a vault may have a name of 1,444 characters (owner decision D73) | AZ-4779 |
| 1.8.0 | 2026-12-24 | `FileVersions`: list, read and restore earlier versions (ADR-026) | AZ-4792 |
