# Implementation Report: Google Drive import (AZ-4721)

**Date**: 2026-12-20 | **Branch**: `dev` | **Batches**: 276 to 284, 7 tasks (AZ-4722 to AZ-4726, AZ-4731, AZ-4732)

A person connects their Google Drive (read-only), picks the whole Drive or chosen folders, and the server copies it
into a folder of theirs, with progress pushed live, pause, resume and cancel, a skipped list with reasons, and "Keep in
sync" that follows Drive's changes afterwards. Disconnect stops it and revokes the access at Google; erasing the account
revokes it too; connect and disconnect are in the audit log.

**Decided by the owner**: D1 to D20 in `_docs/02_task_plans/google-drive-import/decisions.md` (D17, D19, D20 on
2026-12-20 after the first feature assessment).

Batches 276 to 283 were written on a Mac clone; batch 284 and the Linux checks ran on zxstation.

## Completeness

| Task | Class | Evidence |
|------|-------|----------|
| AZ-4722 connect, the sealed token | PASS | `batch_276`-`batch_279_loop10_report.md`; `01_identity/tests/google_drive.rs`, `11_http_api/tests/it/identity/google_drive.rs` |
| AZ-4723 plan and copy | PASS | `batch_280_loop10_report.md`; `03_transfer/tests/transfer/drive_import.rs`, `plan_tests.rs`, `listing_tests.rs` |
| AZ-4724 keep in sync | PASS | `batch_281_loop10_report.md`; `drive_sync.rs`, `sync_tests.rs` |
| AZ-4725 progress frames | PASS | `batch_282_loop10_report.md`; `progress_tests.rs`, `drive_progress.rs`, `drive_frames/tests.rs` |
| AZ-4726 the page | PASS | `batch_283_loop10_report.md`; `view.test.ts`, `GoogleDriveImportPage.test.ts` (first run on Linux at batch 284) |
| AZ-4731 folder picker | PASS | `batch_284_loop10_report.md`; `folders.rs`, `drive_import.rs` (picker, malformed ids), `google_drive_folders.rs`, `picker.test.ts` |
| AZ-4732 revoke at erase, audit | PASS | `batch_284_loop10_report.md`; `01_identity/tests/google_drive_erase.rs`, `07_admin/tests/purger/drive_grant.rs` |

A search for stand-ins (`todo`, `stub`, `placeholder`, `not implemented`) in the feature's sources found none.

## System Pipeline Audit

| Pipeline | State | Evidence |
|----------|-------|----------|
| Connect: page, 11 routes, 01 with the sealed token | WIRED | 11 integration tests over 01 on PostgreSQL with the in-process provider |
| Pick folders: page, 11 route, 03, Google | WIRED to a fake Google | `drive_import.rs` with the fake `DriveSource`; the HTTP route over a recording port |
| Plan, copy, sync on 12's scheduler | WIRED to a fake Google | `drive_import.rs`, `drive_sync.rs` |
| Progress frames to the open page | WIRED | `tests/it/realtime/drive_import.rs`, the page tests |
| Erase revokes the grant | WIRED | the server builds the purger `.with_drive_grants(...)` (`server/src/root/lists.rs`); `drive_grant.rs`, `google_drive_erase.rs` |
| The same against Google itself | NOT RUN | needs the OAuth client, whose only redirect is `https://drive.zxsanny.com/...`: the loop's smoke decides (plan `## Needs`) |

## Limits

- Folders shared with the person are not in the picker; the "Include files shared with me" switch copies them all.
- An admin reset leaves a Drive connection in place (AZ-4732 `## Excluded`).
- Retiring a master key strands sealed refresh tokens: the page then says "reconnect needed".
- Up to 100 people until Google's app review (setup doc, "Later: more than 100 people").
