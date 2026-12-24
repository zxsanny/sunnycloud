# ADR-027: People without an account send files through an upload link

- **Status**: Accepted
- **Date**: 2026-12-24
- **Deciders**: the project owner (D78 to D80); the rest checked by an independent review, `_docs/02_task_plans/upload-links/decisions.md`

## Context
A share link lets a visitor download one file. The owner of a folder cannot ask a person without an account to send files. This is the first write access without an account, so it has to bound what a stranger can use up, see and change.

## Decision
- **One table, one pipeline.** An upload link is a row of `share_links` with a total size limit; a row without one is a download link. Uploads through it use the existing sessions, blocks and commits, with a third kind of access (`Access::Link`) beside the account and the member of a share.
- **Where**: a live folder of the owner. Not a file, not the account's root folder, nothing in a vault. A folder with a live upload link cannot become a vault. A download route refuses an upload link by its kind and by its target, and the other way round.
- **What a visitor can do**: add new files directly in that folder. A taken name gets a free one. They cannot replace, rename, delete, list or read.
- **What a visitor learns**: the folder's name, the expiry, the space left, and "received". No id, no new name, never that a name or a content is known. The owner's quota, the free-space floor and a full disk give one answer: "cannot receive this file now".
- **The limit** (D78): 10 GiB by default, set per link. Received files and unfinished uploads count together, decided under the account lock. Deleting a received file gives nothing back. At most 10,000 files per link, since empty files have no size. The expiry is 7 days by default, as for download links.
- **The link is the sender** of its uploads (`upload_sessions.created_by`). It therefore has its own upload places and block places and takes none of the owner's. Visitors of one link are told apart by the unguessable upload id and client key; there is no visitor identity, as it would be self-declared.
- **The end of a link**: every request opens the link again, and the checkpoint and the commit check it in their transaction under the account lock. A block that began before a revoke may still be acknowledged, but is never committed. A revoke ends the link's sessions, so their space is free after about a minute; a session never outlives its link.
- **Password**: the grant of an upload link lasts until the link expires, at most 24 hours, since ten minutes would stop a long upload. A revoke still works at once.
- **Who sent it**: the revision keeps the id of the link, without a foreign key, so a deleted link never turns the file into the owner's own. The version history says "Received through an upload link". One audit event per received file holds link, file and the sender's internet address, kept for a year like the others (D79).
- **No virus scan** (D80): the dialog warns that received files are not checked and sync to the owner's computers.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| A table and service of its own for upload links | A second token, password and limit mechanism |
| Treat the link as a member of a share | `revisions.created_by` refers to accounts, and a member may replace and list |
| A cookie per visitor | Self-declared; protects nothing the upload id does not |
| A stored counter of reserved bytes | Every way an upload can end would have to release it |
| Space comes back when a file is deleted | A stranger could refill the folder for as long as the owner tidies it (D78) |

## Consequences
- Visitors of one link share its 8 upload places; one of them can hold all for up to a day. The page waits and tries again; the owner's remedy is a revoke.
- The buffer for blocks is shared by the server; about 16 busy links fill it, and everyone's uploads then wait.
- When the folder is deleted, unfinished uploads keep their space for up to 24 hours.
- The name of the folder is shown to strangers. The dialog says so.
- A sender's internet address is personal data; the log keeps it for a year.
