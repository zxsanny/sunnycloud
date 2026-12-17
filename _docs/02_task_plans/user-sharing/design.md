# Sharing with users: design draft

**Status**: accepted by the owner on 2026-12-16 (ADR-020; `decisions.md` D1, D2, both checked against an independent opinion). Epic E-34.
**Asked by the owner (2026-12-16)**: share a file or folder with users of this server by user id, through a sharing table; the other person may view, or also edit; it must be able to grow into team spaces.
**Not asked**: syncing a shared folder to the other person's computer.

## 1. What a user gets

- **Share** on a file or a folder: pick a person by name, choose "can view" or "can edit". The same dialog lists who has access, changes the role and stops sharing.
- The other person finds it under **Shared with me** in the web app.
- Can view: open, preview and download. Can edit: also upload, replace, create folders, rename, move and delete **below** the shared item, and replace the content of a shared file.

## 2. The table

```
node_shares
  id          uuid         primary key
  account_id  uuid         whose file it is
  node_id     uuid         the shared file or folder; (node_id, account_id) -> nodes, on delete cascade
  member_id   uuid         who it is shared with -> accounts
  role        text         'viewer' | 'editor'
  created_at  timestamptz
  unique (node_id, member_id); check (member_id <> account_id)
```

Row-level security: the owner and the member see the row and may delete it (a member can leave a share); only the owner adds or changes one. Component: 06_sharing. Ending a share deletes the row; the audit log keeps the history. Refused as a shared item: the top folder of an account, anything in a vault. Refused as a member: an account that is not active.

## 3. Access

1. The other person's requests go to their own address prefix, `/api/v1/received-shares/{share_id}/…`. The routes for a person's own files do not change at all, so deployed clients and the cross-account test of AC-59 stay as they are.
2. The check reads the share by id and member: no row, 404. It yields a typed scope (owner, person, top item, role) that nothing else can build.
3. The scope goes into the ports of 02 and 03 in place of the bare account id, and **02 checks inside its own transaction** that the item is the shared one or lies below it, else 404. A check at the door alone is not enough: a save with `base_revision` writes to that revision's file and ignores the folder in the request (`src/components/03_transfer/src/commit.rs:171`), and `get_revision` checks the account only (`src/components/02_tree/src/revision_repo.rs:21`).
4. A viewer who writes gets 403. Both accounts must be active. Row-level security runs as the owner, so it does not protect the owner's other files here: the check of step 3 does.
5. A write takes the owner's account lock and then reads the share again. Ending a share takes effect at once, and the owner's call then waits for the one write that is running. An item moved out wins or loses against the write as a whole.
6. Browser sessions only. A device token gets 403.
7. Not offered under this prefix, because they answer for the owner's whole account: hash lookup, thumbnail states by hash, the change feed, search by device. Not shown: the parent of the shared item, `client_meta`, kept old revisions (also not to an admin).

## 4. What changes when the person and the owner differ

| Topic | Rule |
|---|---|
| Storage | counts against the owner |
| Author | `revisions.created_by` names the person; conflict copies carry the person's name |
| Upload sessions | keyed by owner and person, so two people never share one; only the person who started it can continue it |
| Limits on parallel uploads | counted per person |
| Share ends during an upload | the commit is refused; the started upload expires as usual |
| Shared item itself | an editor cannot rename, move or delete it, or move anything out of it |
| Saving a file that was deleted meanwhile | brings it back below the shared folder; never the shared folder itself or anything above it |
| Saving a file that was moved out meanwhile | becomes a new file inside the shared folder; the moved file is not touched |
| A shared single file | content only, always based on a revision; a conflict copy lands in the owner's folder. A save based on an older or unknown revision becomes current and the other content is kept as a copy (D4) |
| Sharing onward | only the owner |
| Vaults | a vault cannot be shared; inside a shared folder it is hidden, and an editor cannot delete or move a folder that contains one |
| Account deleted | the owner's deletion ends the shares with the files; the member's deletion removes the rows that name them, and what they wrote into other people's folders stays there |
| Live updates | an open shared folder gets pushed changes of that folder only, over the existing web socket |

## 5. Growing into team spaces

A space is an account nobody signs in to, whose top folder is shared through this table. Its members are rows here; the check, the author, the upload keys and the limits are the same. Still to build then: space accounts and their admin, one feed per tree and desktop sync. Changed then: the top folder of a space may be shared, and the live updates of one folder are replaced by the space's own feed. Neither model moves an existing shared folder into a space; that stays a copy.

## 6. Limits the owner should know

- An editor's deletion is real: users have no trash. The operator can restore within the retention (7 days by default).
- The owner's desktop app applies what an editor does, deletions included.
- Moving a private file into a shared folder shows it to everyone on that share at once. The web app warns.
- An editor can fill the owner's storage. Uploads that an editor had started when the share ended keep their reserved space until they expire, up to 24 hours after their last progress; the owner cannot end them sooner.
- An editor can find out how much free storage the owner has, by trying uploads of different sizes (accepted by the owner, 2026-12-17).
- After a restore from an older backup, ended shares come back and newer ones are gone: the owner reviews them.

## 7. Texts that change

ADR-020 supersedes ADR-018. AC-59 and AC-27 have the exception; AC-84 to AC-89 cover the rules of sections 3 and 4. Contract: `_docs/02_document/contracts/06_sharing/user_shares.md`.

## 8. Work

16 tasks, 59 points (epic E-34): server 46, web 13. Least certain: live updates of one folder (AZ-4674).
