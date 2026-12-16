# Contract: user_shares — access to an item in another account's tree

**Component**: 06_sharing (table, service, guard), 02_tree (the access check), 11_http_api (routes)
**Producer tasks**: AZ-4666 (06), AZ-4667 and AZ-4668 (02)
**Consumer tasks**: AZ-4670 (03), AZ-4671 to AZ-4674 and AZ-4676 (11), AZ-4675 (12), AZ-4677 to AZ-4679 (16)
**Version**: 1.2.0
**Status**: frozen for the server ports; the HTTP section is final for the management routes; the routes under `/received-shares/{share_id}/` follow with AZ-4672 and AZ-4673
**Last Updated**: 2026-12-16

## Purpose

A user may view or edit one file or folder of another account (ADR-020, AC-84 to AC-89). Row-level security runs as the owner on these calls and cannot tell the shared item from the owner's other files. The check in 02 is the only barrier.

## Words

| Word | Meaning |
|------|---------|
| owner | the account whose tree holds the item |
| member | the user it is shared with |
| top | the shared file or folder |
| reach | the top and every live node below it, vault nodes excluded |

## Table `node_shares` (owner: 06)

Audit: a grant and a role change are `share_created` with the role, an end and a leave are `share_revoked`; the subject is `user_share`, the detail holds ids only.

`id` uuid primary key; `account_id` (owner); `node_id`, with `(node_id, account_id)` to `nodes` on delete cascade; `member_id` to `accounts`; `role` `viewer` or `editor`; `created_at`. Unique `(node_id, member_id)`; `member_id <> account_id`.
Row-level security: owner and member read and delete; only the owner inserts and updates.

`revisions.created_by` (owner: 02): the member who wrote the revision; NULL means the owner, or a member whose account is gone.

## Ports

**`UserShareService`** (06)

| Method | Rule |
|--------|------|
| `grant(owner, node, member, role)` | Creates the share, or changes the role of the existing one. `TargetNotFound`: gone or foreign node. `TargetNotShareable`: the account's root, or a node in a vault. `MemberNotFound`: unknown, not active, or the owner. |
| `list(owner, node)` | The node's shares, oldest first. An unknown or foreign node has none. |
| `end(owner, node, member)` | Idempotent. |
| `leave(member, share)` | Idempotent: an unknown or foreign share succeeds and changes nothing. |
| `received(member)` | Shares of live items of active owners, newest first, with the item (from `SharedTree::live_tops`) and the owner's name. |
| `open(member, share)` | The `SharedScope`. One `NotFound` for unknown, foreign, ended, and an owner who is not active. Never cached. |

**`SharedScope`**: share id, owner, member, top, role. Only `open` builds one in production code (`scripts/ci/check-db-gates.sh`, gate `shared-scope`).

**`ShareGuard::hold_for_write(tx, scope)`** (06, called by 02): reads the share row `FOR SHARE` in the caller's transaction. `Ended` when it is gone, `ReadOnly` when its role is now `viewer`.

**`SharedTree`** (02): `live_tops` (the live ones among many shared items), and `get_node`, `list_children`, `resolve_live_file`, `get_revision`, `create_folder`, `update_node`, `delete_node`, each with a `SharedScope` in place of the account id.

**`PeopleDirectory`** (01): `find(caller, text)`, at most 20 active users by a part of their name; `describe(caller, ids)`. Id, name and whether the account is active, nothing else.

**`SharedTree::publish(scope, label, entries, effects, now)`** (02): `TreeCommit::publish` into the owner's tree. `label` is the person's name, used in the names of conflict copies. Whole call: `Forbidden` (viewer), `NotFound` (the share ended, or the owner is not active). One entry outside the reach: `NotFound` for a file, `ParentNotFound` for a folder.

## Rules of 02

1. **Order of a write**: role in the scope (`viewer` is `Forbidden`, before any node is read), `ensure_active(owner)` (an inactive owner is `NotFound`), `hold_for_write`, the owner's account lock, then the checks, then the change.
2. **Reach**: every node named by the caller, and the node of every named revision, lies in the reach. Otherwise the answer is the one for a random id. A deleted item is outside the reach, so repeating a delete is `NotFound`.
3. **The top**: never renamed, moved or deleted through a share (`Forbidden`). A top that is deleted, or lies in a deleted folder, makes every answer `NotFound`.
4. **Moves**: the node and its new parent are both in the reach.
5. **Vaults**: not in the reach and not listed. Deleting or moving a folder with a vault below it is `VaultBoundary`. 20 creates a vault under the owner's account lock, so this check holds until the commit.
6. **A save**: on a file in the reach by its revision, or a new file in a folder in the reach. It may bring back deleted folders below the top, never the top or anything above it.
7. **Revisions**: only the current one of a file can be read; a kept older one is `NotFound`.
8. **A shared single file**: its content may be saved. A conflict copy lands beside it, outside the reach.
9. **Not shown**: the parent of the top, `client_meta`. A member's save stores no `client_meta` either: it names the owner's devices.

## Invariants

- Without a share, a member's answer equals the answer for a random id.
- A write commits before `end` returns, or is refused. No write of a member commits after it.
- The calls for a person's own tree are unchanged: same ports, same statements.

## HTTP (11; session only, a device token gets 403)

| Method | Path | Port |
|--------|------|------|
| `GET` | `/api/v1/people?name=` | people lookup of 01 (AZ-4669) |
| `GET` | `/api/v1/nodes/{id}/members` | `list` |
| `PUT`, `DELETE` | `/api/v1/nodes/{id}/members/{member_id}` | `grant`, `end` |
| `GET` | `/api/v1/received-shares` | `received` |
| `DELETE` | `/api/v1/received-shares/{share_id}` | `leave` |
| as the personal routes | `/api/v1/received-shares/{share_id}/nodes/…`, `/uploads/…`, `/staged-uploads/…`, `/commits`, `/commits:batch` | `open`, then `SharedTree`, 03, 08 |

| Route | Request | Answer |
|-------|---------|--------|
| `GET /people` | `name`, optional | 200 `{items: [{id, name}]}` |
| `GET /nodes/{id}/members` | | 200 `{items: [{member_id, name, role, created_at}]}` |
| `PUT .../members/{member_id}` | `{role}`: `viewer` or `editor` | 204 |
| `DELETE .../members/{member_id}` | | 204 |
| `GET /received-shares` | | 200 `{items: [{share_id, owner_id, owner_name, role, created_at, item}]}`, `item` as in `GET /nodes/{id}` |
| `DELETE /received-shares/{share_id}` | | 204 |

Refusals: `TargetNotFound`, `MemberNotFound` and `NotFound` 404 `not_found`; `TargetNotShareable` 422 `target_not_shareable`; a malformed id, name or body 400 `invalid_request`.

Not offered under the prefix: `/revisions:lookup`, `/thumbnail-states`, `/changes`, `/revisions?client_device=`, kept old revisions.

## Change log

| Version | Date | Change |
|---------|------|--------|
| 1.0.0 | 2026-12-16 | First version (AZ-4665) |
| 1.1.0 | 2026-12-16 | `SharedTree::publish`, which stores no `client_meta`; repeating a delete is `NotFound`; vault creation takes the account lock (AZ-4667, AZ-4668) |
| 1.2.0 | 2026-12-16 | Bodies, answers and codes of the management routes (AZ-4671) |
