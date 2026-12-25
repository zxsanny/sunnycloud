# Contract: user_shares — access to an item in another account's tree

**Component**: 06_sharing (table, service, guard), 02_tree (the access check), 03_transfer (uploads), 11_http_api (routes)
**Producer tasks**: AZ-4666 (06), AZ-4667 and AZ-4668 (02), AZ-4670 (03)
**Consumer tasks**: AZ-4671 to AZ-4674 and AZ-4676 (11), AZ-4675 (12), AZ-4677 to AZ-4679 (16)
**Version**: 1.10.0
**Status**: frozen for the server ports; the HTTP section is final
**Last Updated**: 2026-12-23

## Purpose

A user may view or edit one file or folder of another account (ADR-020, AC-84 to AC-89). Row-level security runs as the owner on these calls and cannot tell the shared item from the owner's other files. The check in 02 is the only barrier.

## Words

| Word | Meaning |
|------|---------|
| owner | the account whose tree holds the item |
| member | the user it is shared with |
| top | the shared file or folder |
| reach | the top and every live node below it, vault nodes excluded unless the top is that vault's root (ADR-021) |

## Table `node_shares` (owner: 06)

Audit: a grant and a role change are `share_created` with the role, an end and a leave are `share_revoked`; the subject is `user_share`, the detail holds ids only.

`id` uuid primary key; `account_id` (owner); `node_id`, with `(node_id, account_id)` to `nodes` on delete cascade; `member_id` to `accounts`; `role` `viewer` or `editor`; `created_at`. Unique `(node_id, member_id)`; `member_id <> account_id`.
Row-level security: owner and member read and delete; only the owner inserts and updates.

`revisions.created_by` (owner: 02): the member who wrote the revision; NULL means the owner, or a member whose account is gone.

## Ports

**`UserShareService`** (06)

| Method | Rule |
|--------|------|
| `grant(owner, node, member, role)` | Creates the share, or changes the role of the existing one. `TargetNotFound`: gone or foreign node. `TargetNotShareable`: the account's root, or a node in a vault other than its root (ADR-021: the vault root may be shared). `MemberNotFound`: unknown, not active, or the owner. A role set to `viewer` waits as `end` does. |
| `list(owner, node)` | The node's shares, oldest first. An unknown or foreign node has none. |
| `end(owner, node, member)` | Idempotent. The share ends at once; the call then returns after the one write that had read the share before. When that wait fails, the share has ended all the same, and the call can be repeated. |
| `leave(member, share)` | Idempotent: an unknown or foreign share succeeds and changes nothing. |
| `received(member)` | Shares of live items of active owners, newest first, with the item (from `SharedTree::live_tops`) and the owner's name. |
| `open(member, share)` | The `SharedScope`. One `NotFound` for unknown, foreign, ended, and an owner who is not active. Never cached. |

**`SharedScope`**: share id, owner, member, top, role. Only `open` builds one in production code (`scripts/ci/check-db-gates.sh`, gate `shared-scope`).

**`ShareGuard::hold_for_write(tx, scope)`** (06, called by 02 and 03): takes the owner's account lock, then reads the share row, both in the caller's transaction. `Ended` when it is gone, `ReadOnly` when its role is now `viewer`. The row itself is not locked, so `end` and `grant` change it and commit without waiting for anyone. After that they take the account lock once: the only write that can have read the old row is the one that holds the lock at that moment, and every write that waits reads the new state. A member can therefore not delay the end of a share, however many writes they queue (D5, 2026-12-17).

**`SharedTree`** (02): `live_tops` (the live ones among many shared items), and `get_node`, `list_children`, `list_folders`, `resolve_live_file`, `get_revision`, `file_to_save`, `create_folder`, `update_node`, `delete_node`, each with a `SharedScope` in place of the account id.

**`SharedTree::watch_folder(scope, folder)`, `folder_changes(scope, watch)`** (02): what the page of an open shared folder is told. `FolderWatch` is what the page holds: the folder, the owner's newest change it knows, and the live items with their content hashes; the caller keeps it. One call reads the owner's next 500 changes, and all that share the last number; `more` says that the caller asks again at once. `NotFound`: not a live folder in the reach. `TooLarge`: more than 50,000 items.

**`PeopleDirectory`** (01): `find(caller, text)`, at most 20 active users by a part of their name; `describe(caller, ids)`. Id, name, whether the account is active, and `joined_at`, when the account was made: only while another account, in any state, has the same name in any case (D9, 2026-12-17). Nothing else.

**`SharedTree::publish(scope, label, entries, effects, now)`** (02): `TreeCommit::publish` into the owner's tree. `label` is the person's name, used in the names of conflict copies. Whole call: `Forbidden` (viewer), `NotFound` (the share ended, or the owner is not active). One entry outside the reach: `NotFound` for a file, `ParentNotFound` for a folder.

**`SharedUploads`** (03): `start_upload`, `get_upload`, `put_block`, `abort_upload`, `stage_small`, `commit_upload`, `commit_batch`, each with a `SharedScope` in place of the account id; the two commits also take the `label`. `Forbidden`: the member may only view. `NotFound`: the share ended, or the owner is not active.

## Rules of 02

1. **Order of a write**: role in the scope (`viewer` is `Forbidden`, before any node is read), `ensure_active(owner)` (an inactive owner is `NotFound`), `hold_for_write` with the owner's account lock, then the checks, then the change.
2. **Reach**: every node named by the caller, and the node of every named revision, lies in the reach. Otherwise the answer is the one for a random id. A deleted item is outside the reach, so repeating a delete is `NotFound`.
3. **The top**: never renamed, moved or deleted through a share (`Forbidden`). A top that is deleted, or lies in a deleted folder, makes every answer `NotFound`.
4. **Moves**: the node and its new parent are both in the reach.
5. **Vaults**: not in the reach and not listed, unless the share is of that vault's root (ADR-021): then the vault's nodes are the reach, an editor creates, renames, moves and deletes inside the vault, and the vault root itself stays unchanged as every top does. A share whose top is a node inside a vault reaches nothing. Deleting or moving a folder with another vault below it is `VaultBoundary`. 20 creates a vault under the owner's account lock, so this check holds until the commit; it refuses a folder that has a share (`VaultExists`, 409 `vault_exists`), so a share never comes to open a vault the owner did not share.
6. **A save**: on a file in the reach by its revision, or a new file in a folder in the reach. It may bring back deleted folders below the top, never the top or anything above it.
7. **Revisions**: only the current one of a file can be read; a kept older one is `NotFound`.
8. **A shared single file**: its content may be saved. A conflict copy lands beside it, outside the reach, and the answer does not name it: `conflict_copy` is the shared file itself. `file_to_save` answers the shared file for every revision id, because a conflict moves the member's own revision to such a copy; a save based on it then becomes current and keeps the other content (D4, 2026-12-17).
9. **Not shown**: the parent of the top, `client_meta`. A member's save stores no `client_meta` either: it names the owner's devices. A file in a shared vault is the exception both ways: its `client_meta` is the wrapped file key and header, shown to the member and stored from the member's save (ADR-021). Three things can be inferred: `seq` is one counter for the whole account, so it shows how much the owner changes; a new name that a hidden vault has is refused or becomes a copy; and the size of an upload that is refused with `quota_exceeded` shows an editor the owner's free storage (accepted, D6, 2026-12-17).

10. **An open folder**: `folder_changes` names an item only when it lies in the folder at that moment, or when the watch held it. The first is told with its name and content, the second as gone with its id and the number of the change; whether it was deleted, moved or made a vault is not told. An item that the watch did not hold is told as gone only when it was deleted in the folder: it came and went between two calls, and the page may have listed it. One that came and was moved away in that time is not told, because its id would be news of a private item; the page shows it until the folder is opened again. The reach is checked in the statement that reads the changes, and the name of a node outside the folder never leaves the database.

## Rules of 03

1. **Own work**: a session, a staged file and a commit id belong to the owner's account and the person who sent them (`upload_sessions.created_by`, `commit_receipts.created_by`; NULL is the owner). To anyone else a session is `UploadNotFound`, and the same key or commit id starts their own.
2. **Limits**: open sessions and staged files count per person and tree, blocks in flight per person in all trees. The quota is the owner's: every reservation goes through the owner's quota row.
3. **Order**: role in the scope, `ensure_active(owner)`, `hold_for_write`, then the rows. This is the first step of every transaction that writes for a caller: start, staged file, abort, the block that saves the progress, commit.
4. **What a save goes to**: with a `base_revision`, the file from `SharedTree::file_to_save`: in the share, or deleted below the top. For a file shared on its own it is always that file. A file that has left a shared folder is no such file, so the content becomes a new file under `parent_id`; when it leaves between that question and the commit, `commit_upload` asks once more. In a batch such an entry fails with `not_found`, and sending it again saves the new file.
5. **Start**: `parent_id` is not looked at when `base_revision` names a file of the share. `NothingToSend` is answered for that file's current revision and for the person's own committed key, never by name.
6. **After the end of a share**: an upload under way expires as usual and its reservation is released then. The owner cannot abort it.

## Invariants

- Without a share, a member's answer equals the answer for a random id.
- A write commits before `end` returns, or is refused. No write of a member commits after it. The same holds for a role that `grant` sets to `viewer`.
- The calls for a person's own tree are unchanged: same ports, same statements.

## HTTP (11; session only, a device token gets 403)

| Method | Path | Port |
|--------|------|------|
| `GET` | `/api/v1/people?name=` | people lookup of 01 (AZ-4669) |
| `GET` | `/api/v1/nodes/{id}/members` | `list` |
| `PUT`, `DELETE` | `/api/v1/nodes/{id}/members/{member_id}` | `grant`, `end` |
| `GET` | `/api/v1/received-shares` | `received` |
| `DELETE` | `/api/v1/received-shares/{share_id}` | `leave` |
| `GET` (files also `HEAD`) | `/api/v1/received-shares/{share_id}/nodes/{id}`, its `/children`, `/content`, `/thumbnail`, `/transcode`; `/revisions/{id}`, its `/content` | `open`, then `SharedTree`, 03, 08 |
| `POST`; `PATCH`, `DELETE` | `/api/v1/received-shares/{share_id}/nodes`; `/nodes/{id}` | `open`, then `SharedTree` |
| as the personal routes | `/api/v1/received-shares/{share_id}/uploads/…`, `/staged-uploads/…`, `/commits`, `/commits:batch` | `open`, then `SharedUploads`; the `label` of a commit is the caller's name from `PeopleDirectory::describe` |

| Route | Request | Answer |
|-------|---------|--------|
| `GET /people` | `name`, optional | 200 `{items: [{id, name, joined_at}]}`; `joined_at` is null when no other account has the name |
| `GET /nodes/{id}/members` | | 200 `{items: [{member_id, name, joined_at, role, created_at}]}`; `joined_at` as above, `created_at` is the share's |
| `PUT .../members/{member_id}` | `{role}`: `viewer` or `editor` | 200 `{emailed}`: whether a person newly given a vault was told by email; null when no mail was due |
| `DELETE .../members/{member_id}` | | 204 |
| `GET /received-shares` | | 200 `{items: [{share_id, owner_id, owner_name, role, created_at, item}]}`, `item` as in `GET /nodes/{id}` |
| `DELETE /received-shares/{share_id}` | | 204 |

Refusals: `TargetNotFound`, `MemberNotFound` and `NotFound` 404 `not_found`; `TargetNotShareable` 422 `target_not_shareable`; a malformed id, name or body 400 `invalid_request`.

Opening and changing an item: bodies, headers and codes are those of the personal routes. 11 opens the share again on every request, and hands 03 and 08 only the file or revision that 02 has just answered, with the owner's account. An old revision is 404 under `/revisions/{id}`, for an administrator too. A download that has started runs to its end, also when the share ends meanwhile.

Not offered under the prefix: `/revisions:lookup`, `/thumbnail-states`, `/changes`, `/revisions?client_device=`. Earlier versions are offered to people who may edit, and only below `/nodes/{id}/versions` (ADR-026).

Live updates of an open folder: frames 0x10, 0x11 and 0x30 to 0x34 of `11_http_api/realtime.md`.

## Mail about a shared vault (AZ-4758)

`grant` answers `ShareEmail`. A mail is due only for a new share of a vault root on a server with a mail account (`smtp_*`); a role change, a file or a folder sends none (`NotDue`). It goes out after the share is committed, for at most 10 seconds, to `PeopleDirectory::mail_address` (01). The share stands whatever becomes of the mail: refused, no known address, or more than 20 mails of this owner in an hour are all `NotSent`, and the reason is never told, so the owner learns nothing about the person's address. The mail holds the two names, the vault's name and the link `/shared/{share_id}/vault`, never the passphrase. Logs hold ids only.

## Change log

| Version | Date | Change |
|---------|------|--------|
| 1.0.0 | 2026-12-16 | First version (AZ-4665) |
| 1.1.0 | 2026-12-16 | `SharedTree::publish`, which stores no `client_meta`; repeating a delete is `NotFound`; vault creation takes the account lock (AZ-4667, AZ-4668) |
| 1.2.0 | 2026-12-16 | Bodies, answers and codes of the management routes (AZ-4671) |
| 1.3.0 | 2026-12-16 | `SharedUploads` and the rules of 03; `SharedTree::file_to_save` (AZ-4670); the routes that open and change an item (AZ-4672) |
| 1.4.0 | 2026-12-17 | The upload and commit routes (AZ-4673) |
| 1.5.0 | 2026-12-17 | `hold_for_write`, `grant` and `end` wait in one queue; a late save to a file shared on its own is kept (AZ-4680) |
| 1.6.0 | 2026-12-17 | `watch_folder` and `folder_changes`, rule 10 of 02 (AZ-4674) |
| 1.7.0 | 2026-12-17 | A share ends or becomes view only at once, and the call then waits for the running write; `hold_for_write` locks no row (AZ-4681) |
| 1.8.0 | 2026-12-17 | `joined_at` of a person whose name another account has too (AZ-4682) |
| 1.9.0 | 2026-12-19 | A vault root may be shared: its vault is the reach, `client_meta` of vault files is shown and stored for members, a shared folder is not made a vault (ADR-021, AZ-4711) |
| 1.10.0 | 2026-12-23 | `grant` answers `ShareEmail`, `PUT .../members/{member_id}` answers 200 `{emailed}` instead of 204: a person is told by mail about a vault newly shared with them (AZ-4758) |
