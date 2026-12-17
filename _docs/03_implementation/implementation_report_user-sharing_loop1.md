# Implementation Report: sharing with users (E-34)

**Date**: 2026-12-17 | **Branch**: `dev` | **Batches**: 234 to 242, 17 tasks, 62 points

A person shares a file or folder with another person of the same server, who may view or edit it in the web app. The item stays with its
owner and uses the owner's storage. The share can be changed or ended at any time, and the other side sees that at once.

**Decided by the owner**: D1 to D8 in `_docs/02_task_plans/user-sharing/decisions.md`.

## Completeness

| Task | Class | Evidence |
|------|-------|----------|
| AZ-4665 to AZ-4679, AZ-4680, AZ-4681 | PASS | AC-82 to AC-85 in `_docs/02_document/tests/traceability-matrix.md`, the batch reports 234 to 242 |

A search for stand-ins (`todo`, `stub`, `placeholder`, `not implemented`) in the sources of the feature found none.

## System Pipeline Audit

| Pipeline | State | Evidence |
|----------|-------|----------|
| Share dialog, API, sharing table | WIRED | two accounts on the whole stack, see below |
| A member's upload: page, Worker, member routes, transfer, tree, file store | WIRED | the same: one small file and one of 12 MiB |
| Live updates of an open shared folder, both ways | WIRED | the same |
| The end of a share, seen by the open page | WIRED | the same |

**Two accounts on the whole stack** (2026-12-17, merged `dev`, release web app, real server, database and proxy; Chromium and Firefox):
the owner shares a folder for editing; the member finds it, uploads a small and a large file, makes a folder and edits a text; the owner
sees each of them without a reload, and the member sees the owner's. Every change of the member went to `/api/v1/received-shares/...`.
The owner's own addresses answer the member with 404. Lowered to viewing, the page offers no changes. Ended, the open page lets go of the
folder. The script was thrown away: the owner wants no new integration tests (2026-12-02).

## Limits

- Web app only. Shared folders are not synced to a computer and not shown in the phone apps (E-34, "Not in this epic").
- An editor can find out roughly how much free storage the owner has (D6, accepted).
- After a restore from an older backup, shares that had ended since are back; the people who share look through them
  (`deployment_procedures.md`, "Backup and restore").
- Open points and ideas: `cumulative_review_batches_240-242_loop1_report.md`, "Carried forward".
