# Contract: upload links (visitors without an account send files)

**Component**: 06 sharing, with 03 transfer, 02 tree and 11 http_api
**Producer task**: AZ-4787 (link), AZ-4788 (receiving). Decision: ADR-027
**Version**: 1.1.0
**Status**: frozen
**Last Updated**: 2026-12-24

An upload link lets a visitor add files to one folder of its owner. The visitor can do nothing else, and no answer tells
what the folder or the account holds.

## Ports
| Port (owner) | Method | Meaning |
|---|---|---|
| `PublicShareService` (06) | `authorize_upload(token, grant?, client_ip)` -> `UploadLinkScope{link_id, owner, folder, expires_at, client_ip}` | The reads, password rule and counting of `open`; every other link is `NotFound` |
| `UploadLinkGuard` (06, called by 03 inside a transaction in the owner's scope) | `hold` | Takes the owner's account lock, then reads the link as it is now: `Ended` when revoked or expired |
| | `check_room(open, size)` | After `hold`: `Full` when received + open + `size` bytes pass the limit, or received + open files reach 10,000 |
| | `received(file)` | After `hold`: counts the file for good and writes the `file_received` audit event in the same transaction |
| `UploadLinkSessions` (03, called by 06 in the transaction of a revoke) | `end(owner, link_id, now)` | The unfinished uploads of the link expire now; the reaper frees their space on its next cycle |
| `LinkUploads` (03) | `start_upload`, `get_upload`, `put_block`, `abort_upload`, `stage_small`, `commit_upload`, `commit_batch` | The calls of a member, with an `UploadLinkScope`; a request names no folder, no revision and no content hash |
| `TreeCommit` (02) | `publish_received(owner, link_id, entries, effects, now)` | `publish` whose revisions keep the link's id (`revisions.upload_link_id`) |

## Rules
1. Every request opens the link again; every checkpoint, start, stage and commit also holds it under the owner's account lock.
   A revoke takes that lock first, so nothing of the link is saved after it.
2. Every file is a new node in the link's folder; a taken name gets a free one (label `upload link`).
3. Sessions, staged files, commit receipts and the limits on parallel work belong to the link as one sender
   (`created_by` = link id), never to the owner. All visitors of a link are that one sender, so upload keys are random UUIDs
   and nothing lists uploads.
4. A session never lasts longer than its link.
5. The bytes count against the owner's quota like any other file.
6. The links of one owner have 16 places together (`max_writes_per_account`) for requests that write, blocks aside: they all
   wait for that owner's lock with a database connection in hand. One more is 503 `overloaded`, before its body is read.

## Answers to a visitor
| Answer | Covers |
|---|---|
| 404 `not_found` | unknown, revoked, expired or download link; folder deleted or in a vault; owner's account not active |
| 401 `password_required` | password link without a valid grant |
| 507 `upload_link_full` | the link's own limit of bytes or files |
| 507 `cannot_receive` | the owner's quota, the free-space floor or a full disk: not told apart |
| 503 `overloaded` | every place for writes of the owner's links is taken; `Retry-After` 1 s |
| 410 `upload_session_gone` | an upload that ended, or that is not the link's |
| `{"outcome": "received"}` | saved; also a start whose key was finished before. No id, no name |

A repeated `commit_upload` after its answer was lost gets 410; the start with the same key then answers `received`.

## Change log
| Version | Date | Change | Task |
|---|---|---|---|
| 1.0.0 | 2026-12-24 | Initial contract | AZ-4788 |
| 1.1.0 | 2026-12-24 | Guarantee 6: the places for writes, 503 `overloaded` | AZ-4789 |
