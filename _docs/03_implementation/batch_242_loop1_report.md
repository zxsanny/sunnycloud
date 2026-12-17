# Batch Report

**Batch**: 242
**Tasks**: AZ-4679_web_shared_editing
**Date**: 2026-12-17
**Tracker**: In Testing with this commit
**Last cumulative review**: batches 240-242, with this batch

1. An editor uploads, makes folders, renames, moves, deletes and edits texts below a shared folder, as in the own files.
2. A large upload into a shared folder goes on there after the tab was closed.
3. Moving an own item into a shared folder names the people who will see it, before the move.
4. Files can no longer reach another folder by accident: neither through a repeated file name nor through opening a folder during a large drop.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4679_web_shared_editing | Done | `web/src/lib/{files,transfer}`, `web/src/pages/{FilesPage,SharedWithMePage}.svelte`, `web/src/pages/files` (`MoveDialog`, `folderPeople`, `TextEditor`, `TransfersPanel`, `access`, `refusals`) | 3 new files, 11 adapted | None |

## AC Coverage

| AC | Test |
|----|------|
| AC-1 (edit) | `SharedEditing.test.ts` (folder, rename, move, delete, upload, drop, text editor, a role that was lowered); `service.shared.test.ts` (small, large, folder, continued and cancelled uploads, saves) |
| AC-1 (the owner sees it live) | server tests of batches 236 to 239: `sharing/received_changes.rs`, `shared_commits.rs`, `realtime/shared_folder.rs` |
| AC-2 (who will see it) | `MoveDialog.people.test.ts` |

## Discovered during implementation

- The independent reader found two ways to send a private file into somebody else's folder by accident. Both were asked and fixed
  (D7 and D8 in `user-sharing/decisions.md`).
- Looked at in Chromium, light and dark, at 1200 and 375 px, with a stand-in server. The end-to-end suite (`web/tests/e2e`) needs the whole
  stack and was not run here.

## Deliberate breaks

49 rules were removed one at a time. 45 were caught at once. Four showed a gap in the tests: cancelling a running upload, reading a text
and reading it again after a conflict, and a path whose top is not known. The tests were made stricter and catch them now.

## Code Review Verdict: PASS
`reviews/batch_242_loop1_review.md`, and `cumulative_review_batches_240-242_loop1_report.md`.

## Test Suite

Every local check of `ci_cd_pipeline.md` ran on the finished code. Passed on 2026-12-17:

- server: lint, 4,391 workspace tests with the coverage gate, migrations, the vault and test-clock builds;
- the pinning, licence, SQL and database gates and the script tests;
- web: typecheck, lint, 1,228 unit tests, 7 browser specs, build, client drift, audit.

The step that installs Chromium's system packages needs `sudo`, which this session does not have; the steps after it ran on their own.

## Commit

`[AZ-4679] Sharing: editing in a shared folder in the web app`
