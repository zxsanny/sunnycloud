# Batch Report

**Batch**: 237
**Tasks**: AZ-4673_http_shared_uploads
**Date**: 2026-12-17
**Tracker**: AZ-4673 In Testing with this commit
**Last cumulative review**: batches 234-236 (with this commit)

A person with edit rights can now upload files into a folder that somebody shares with them, through the API. Small files,
large files in blocks and whole batches work as in one's own folders. The files belong to the owner of the folder. There are no
pages yet (AZ-4677 to AZ-4679).

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4673_http_shared_uploads | Done | `11_http_api/src/registry/shared_uploads/*` (new), `registry/transfer/*` (shared with the personal routes), `services.rs`, `src/server/src/root/{api,domain}.rs`, `src/web/openapi/openapi.json` and the generated client | 3 over HTTP, the two generated matrices | None |

`PgSharedUploads` is wired here, because the server does not build without it.

## AC Coverage

| AC | Test |
|----|------|
| AZ-4673 AC-1 | `sharing::received_uploads::an_editor_uploads_into_the_owners_tree_and_saves_in_their_own_name`; the files on disk and in the database: `shared_uploads` and `shared_limits` of `03_transfer` (AZ-4670) |
| AZ-4673 AC-2 | `sharing::received_uploads::a_viewer_gets_403_and_after_the_end_of_the_share_404` |

## Discovered during implementation

none

## Deliberate breaks

Three rules were removed one at a time: the caller's name on a save, the same for a batch, and reading the request before the
share is opened. The tests caught all three.

## Code Review Verdict: PASS

`reviews/batch_237_loop1_review.md`.

## Test Suite

The local run of `ci_cd_pipeline.md` passed on 2026-12-17: lint, the migrations applied, reverted and applied again on an
empty database, the static gates, their own tests, 4,371 workspace tests with the coverage gate (89.09%, after the old build
folder was cleaned), the server tests with the features `vault` and `test-clock`, and the web checks (1,148 unit tests, the
browser specs, the build, the notices, the API client, the audit). Two things differ from a clean run:

- The step that compares the generated API client with git failed at first, because the new files were not staged yet. After
  staging, the web steps from the browser specs on ran again and passed.
- The step that installs Chromium's system packages needs `sudo`, which this session does not have. The pinned Chromium was
  already installed, so the steps after it ran on their own.

The machine restarted between batch 236 and this one. Nothing in the repository was lost.

## Commit

`[AZ-4673] Sharing: routes to upload into a shared folder`
