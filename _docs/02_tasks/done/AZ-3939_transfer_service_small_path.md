# `TransferService` facade and small-file path: staging, batch commit, queue cap, transfers panel

**Task**: AZ-3939_transfer_service_small_path
**Name**: TransferService and small-file uploads
**Description**: Create the page-facing `TransferService` with `enqueueUpload`, `cancelUpload` and the progress store, the small-file path (staging plus batch commit with a reused commit ID), the in-flight queue cap, file and folder upload controls and the transfers panel
**Complexity**: 5 points
**Dependencies**: AZ-3935_spa_scaffold, AZ-3956_design_tokens_components, AZ-3934_too_many_files_spike, AZ-3950_playwright_web_harness, AZ-3708_tree_folder_mutations, AZ-3737_transfer_stage_small, AZ-3754_transfer_commit_batch, AZ-3829_tree_transfer_feed_handlers
**Component**: 16 web_app (Svelte SPA)
**Tracker**: AZ-3939
**Epic**: AZ-3632 (E-26)
**Note**: WAIVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): `src/web/tests/e2e/transfer-perf.spec.ts` (PT-16-4) was deleted; the heap and timing bounds are waived.
**Ref**: E-26/c09

## Dependencies

### Document Dependencies
- `_docs/02_document/contracts/16_web_app/api_client.md` — client wrapper and error mapping, produced by E-26/c06.
- `_docs/02_document/contracts/03_transfer/upload_service.md` and `commit_service.md` — staging and batch commit, produced by E-14.

## Problem

Most uploads are small files; one request per file and one batch commit keep them fast (AC-40). A retried batch must not create duplicates, a staging cap must not stall the queue, and a 100,000-file selection must not exhaust memory. Pages need one facade and one progress store so no page builds its own upload code.

Points: planned at 3; the approved mockup adds the transfers panel and folder uploads to this row, and it runs PT-16-4, so it is estimated at 5.

## Outcome

- `TransferService` exists with the shape of the contract below; large files are handed to the Worker path (E-26/c10).
- Files up to `small_file_max` are staged and committed in batches; a retry reuses the commit ID and never duplicates.
- At most 200 `File` objects are in flight; a selection above the E-26/c05 limit is refused with `TooManyFiles`.
- Users can upload files and folders and follow every job in the transfers panel (mockup `ui_mockups/web-files.html`, state "Folder").

## Scope

### Included
- Facade methods `enqueueUpload`, `cancelUpload` and the progress store; routing by `small_file_max` from `ServerInfo`.
- Small path: each file staged under its client key, committed in batches of at most `batch_max_entries` with a random UUIDv7 commit ID kept in memory and reused on every retry; `StagedCapReached` → commit what is staged, then stage more; a closed tab abandons the batch.
- Queue cap `web.max_inflight_files` (200) and the `TooManyFiles` refusal at the E-26/c05 limit.
- Typed errors per job with their own message: `InvalidName`, `QuotaExceeded` (507), `SizeTooLarge`, `SessionCapReached`, `FreeSpaceFloor`, `ParentNotFound`, `AccountNotActive`, `TooManyFiles`; other jobs continue.
- Upload controls: pick files, pick a folder (files only), drop files and folders (empty folders only by drag and drop); subfolders created through the API before their files; large trees point to the desktop client.
- Transfers panel: per-job name, bytes and percent, state, "N of M files" for a selection of several files, cancel, dismiss, per-job error lines. (Amended 2026-11-30, batch 150: the mockup's "N of M small files" cannot be shown, because the files of a selection are read lazily under the in-flight cap and how many of them are small is not known up front; large files of a selection also get their own rows.)

### Excluded
- The Worker large path (E-26/c10), resume (E-26/c11), downloads (E-26/c12), the 50 GiB runs (E-26/c19b).

## Acceptance Criteria

**AC-1: Size boundary routes the path (AC-40, IT-16-3)**
Given files of 2 MiB − 1, 2 MiB and 2 MiB + 1 (DS-23)
When they are enqueued
Then the first two are staged under their client keys and committed in one batch, and the third is handed to the block path

**AC-2: Batches and a retried batch (IT-16-3, FT-N-38 browser side)**
Given 300 small files and `batch_max_entries` 100, and the network cut once right after a batch request
When they upload
Then no batch has more than 100 entries, the retried batch carries the same commit ID and gets the stored response, and exactly 300 files exist afterwards

**AC-3: Staging cap does not stall**
Given `max_staged_per_account` 200 and 300 small files
When the server answers `StagedCapReached`
Then the client commits what is staged, then stages the rest, and all 300 end committed

**AC-4: Typed errors per job (IT-16-7, FT-P-79 step 1)**
Given the fault proxy injects each upload error in turn
When jobs run
Then each failed job shows its own message, the other jobs complete, and a 507 also shows the quota notice with used and limit equal to the quota view

**AC-5: Queue cap and selection limit (PT-16-4)**
Given a selection of 10,000 and one of 100,000 tiny files, and a selection above the E-26/c05 limit
When they are enqueued
Then at most 200 `File` objects are in flight (heap snapshot count); at 100,000 files the first upload starts within 15 s (failure above 30 s) and browser memory (all processes) stays at or below 1.5 GB (failure above 3 GB); up to 10,000 files the first upload starts within 5 s (failure above 15 s) and the heap stays at or below 150 MB (failure above 300 MB); the larger selection is refused with `TooManyFiles` and its message, and nothing uploads. (Amended 2026-11-30, batch 150: the owner's restated PT-16-4 of 2026-11-11, `_docs/02_document/components/16_web_app/tests.md` PT-16-4.)

**AC-6: Folder uploads**
Given a picked folder with two nested subfolders and files, and an empty folder dropped on the page
When they upload
Then the subfolders are created before their files and the files land in them; the dropped empty folder is created; an empty folder inside a picked folder is not created (files only)

**AC-7: Cancel**
Given a queued job and a running batch
When each is cancelled
Then the queued job sends no request, the running batch sends nothing further, and files committed before the cancel stay

**AC-8: Transfers panel reflects the store**
Given running, finished and failed jobs
When the panel is open
Then each job shows name, bytes (a single file) or "N of M files" (a selection of several files), state and its error line, and a dismissed job leaves the panel without affecting others (amended 2026-11-30, batch 150: "N of M files", not "small files", because the files are read lazily)

## Non-Functional Requirements

**Performance**
- PT-16-4 (restated by the owner 2026-11-11, `_docs/02_document/components/16_web_app/tests.md` PT-16-4; amended here 2026-11-30): at 100,000 files browser memory of all processes at most 1.5 GB (failure above 3 GB) and first upload within 15 s (failure above 30 s); up to 10,000 files heap at most 150 MB (failure above 300 MB) and first upload within 5 s (failure above 15 s). 10,000 files of up to 1 MiB within 60 s at 20 ms RTT is the system target (AC-40).

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Routing by `small_file_max` at the boundary | Two staged, one to the block path |
| AC-2 | Batch splitting and commit ID reuse on retry | <= `batch_max_entries` per batch; same ID on retry |
| AC-3 | `StagedCapReached` handling | Commit then continue staging |
| AC-5 | Queue cap accounting | Never more than 200 in flight |

## Blackbox Tests

Playwright against the real stack with the fault proxy (harness E-26/c19a).

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2, AC-3 | DS-23 boundary files, 300 small files, cut after batch | IT-16-3 | Paths, batch sizes, no duplicates | AC-40 |
| AC-4 | Injected errors | IT-16-7; FT-P-79 step 1 | Message per job; quota notice values | AC-39 |
| AC-5 | 100,000 tiny files | PT-16-4 | <= 200 in flight; heap and start time bounds | AC-40 |
| AC-6 | Nested folder; empty dropped folder | Folder upload | Folders created; files placed | |
| AC-7, AC-8 | Mixed jobs | Cancel and panel | As stated | |

## Constraints

- Pages call only `TransferService` for uploads; no page calls staging or commit routes.
- The commit ID and staged keys live in memory for the life of the tab only (16 §5).

## Risks & Mitigation

**Risk 1: Retry after a lost response creates duplicates**
- *Risk*: a fresh commit ID on retry would commit twice.
- *Mitigation*: AC-2 fault test with the cut after the request.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The `TooManyFiles` limit comes from E-26/c05 | E-26/c05 | open | Low |
| The status for a batch above the entry limit is 422 `batch_too_large`; a body over the 4 MiB `Batch` class is a separate 413 from the HTTP layer (resolved 2026-11-07, G-11-1); the client never sends more than `batch_max_entries`, so the page is not affected | E-21/c02 | resolved | Low |

## Contract

This task produces/implements the contract at `_docs/02_document/contracts/16_web_app/transfer_service.md` (facade shape, `enqueueUpload`, `cancelUpload`, `progress`, routing rule).
Consumers MUST read that file — not this task spec — to discover the interface.

## Status (batch 150, 2026-11-30)

Gap analysis against the MVP web app, then only the missing parts built (worker of batch 150; tests not run by the worker, the parent runs vitest and the `web` Playwright profile after the join). Line numbers of "Existed before" are of commit 712d1a2.

| AC / scope item | Existed before | Built now |
|---|---|---|
| Facade `enqueueUpload` / `cancelUpload` / progress store, routing by `small_file_max` (AC-1) | `lib/transfer/queue.svelte.ts:55` (`enqueueUpload`, `small: file.size <= limits.smallFileMax` at :71), `service.svelte.ts`, `index.ts` (`transfer`); unit `service.test.ts` "stages files up to 2 MiB…" | `enqueueUpload(selection, parentId, emptyFolders?)` moved to the new layer `lib/transfer/selections.svelte.ts` and takes an `ArrayLike<File \| UploadSource>` (a `FileList` as it is). Browser leg `transfer-small.spec.ts` "IT-16-3 AC-1" (staged keys = batch entries, the third file through `POST /uploads`) |
| Batches of at most `batch_max_entries`, commit ID kept and reused on retry (AC-2) | `queue.svelte.ts:345` (`batchFailed`: same commit ID, transient retry), engine `engine.ts` `batch`; unit "never sends a batch above…", "retries a batch whose answer was lost…" | Browser leg `transfer-small.spec.ts` "IT-16-3 AC-2": the first batch's answer is read from the server and the connection reset; the retry carries the same commit ID and entries and gets an answer equal to the lost one; 300 files |
| `StagedCapReached` → commit, then stage more (AC-3) | `queue.svelte.ts:263` (`capHold`); unit "commits what is staged, then stages the rest…" | Fixed a stall: the queue now also commits when the advertised staging cap or the in-flight cap stops further staging (`flush`). Browser leg "IT-16-3 AC-3" (101st staging request answered 409 `staged_cap_reached`) |
| Typed errors per job, other jobs continue, 507 quota notice (AC-4) | `errors.ts:52` (texts per `UploadError`), `queue.svelte.ts` `fail`/`failWith`, app-level 507 notice `app/handleApiError.ts` `quotaReached`; unit "shows each failed job its own message…", "types a refused session as QuotaExceeded…" | A failed file of a multi-file selection gets its own row (message, Retry, Dismiss). Browser leg `transfer-errors.spec.ts` "IT-16-7 AC-4": each code in turn on the commit, its row's message, the next upload completes, the 507 notice equals the sidebar quota view |
| Queue cap 200 `File` objects in flight, `TooManyFiles` above 100,000 (AC-5) | Selection limit only (`queue.svelte.ts:56`), unit "refuses a selection above the limit…"; every file of a selection was held by the queue at once | `MAX_INFLIGHT_FILES` (`jobs.ts`); a selection waits in `SelectionQueue` and its files are read one by one from the `FileList` only while fewer than 200 are in flight (`holding`); the page passes the picked `FileList` itself and gives each pick a fresh input (clearing the value would empty that list). Unit `service.selection.test.ts` (at most 200 items read while commits are held; no stall when the cap is below `batch_max_entries`). Browser `transfer-perf.spec.ts` "PT-16-4 AC-5" (100,000 files: Chromium heap-snapshot `File` count ≤ 200 while commits are held, first upload, heap peak) and the 100,001-file refusal |
| Folder uploads: pick a folder, drop files and folders, subfolders first, empty folders only by drop (AC-6) | none (a dropped folder was skipped with "Folders are not uploaded yet.") | "Upload folder" (`webkitdirectory`) in `FilesPage.svelte`; drop walk `pages/files/upload/dropTree.ts` (all `readEntries` pieces, running count against the limit, empty folders listed); `lib/transfer/folders.ts` `FolderMaker` creates each folder once, parents first, and adds to a folder of the same name that is already there. Unit `dropTree.test.ts`, `service.selection.test.ts` "folder uploads", `FilesPage.test.ts` drop, `FilesPage.upload.test.ts` pick. Browser `transfer-folders.spec.ts` (real folder pick; the empty-folder drop with scripted entries) |
| Cancel: queued sends nothing, a running batch sends nothing further, committed files stay (AC-7) | Queued and running single jobs (`queue.svelte.ts:116`); a small file whose staging finished after the abort was still committed | `cancelled` flag on a job (staged-after-abort, batch retry of an all-cancelled batch), selection cancel (`cancelGroup`). Unit `service.selection.test.ts` "cancelling a selection"; browser "AC-7" in `transfer-small.spec.ts` |
| Transfers panel: name, bytes/percent, state, "N of M" for batches, cancel, dismiss, error lines (AC-8) | `pages/files/TransfersPanel.svelte` (per-file rows, bytes, lanes, cancel, retry, dismiss, error line); `FilesPage.test.ts` panel tests | One row per multi-file selection ("Trip · 148 files", "92 of 148", bar by count, Cancel, Dismiss; failed and cancelled lines with the count); `FilesPage.upload.test.ts`; browser "AC-8" in `transfer-errors.spec.ts` |

Findings:
- `JobProgress` gains `files: { done, total }`; `enqueueUpload` takes an `ArrayLike` selection and an optional `emptyFolders` argument and returns one id per selection: contract `transfer_service.md` 1.1.0 (2026-11-30).
- The row of a selection says "N of M files", not "N of M small files" as the mockup does: the files are read lazily, so how many are small is not known up front; large files of the selection also get their own rows (scope and AC-8 amended).
- AC-5 and the PT-16-4 line follow the owner's restatement of 2026-11-11 (tests.md PT-16-4; amended above). `transfer-perf.spec.ts` has a 10,000-file leg (5 s / 15 s, 150 MB / 300 MB on the harness heap source) and a 100,000-file leg (15 s / 30 s; the harness heap source only against the 3 GB failure line). The 1.5 GB bound on the memory of all browser processes is NOT-RUN: the harness has no all-process sampler.
- A dropped folder's files are `File` objects of the drop list (the browser gives no lazy list for a drop); the 200 cap applies to the queue, not to that list.

Review fixes (batch 150 review, worker):
- F1: the `StagedCapReached` hold now ends with any end of the batch in flight (`queue.svelte.ts` `endBatch`, used by `batchDone`, the permanent `batchFailed` branch, `resendBatch` and `clearQueue`); before, a batch that failed for good left staging stopped. Proved by `service.refusals.test.ts` "stages and commits the rest when that batch then fails for good" (times out on the old code).
- F2: an existing folder is found by the server's name key (`folders.ts` `nameKey`: NFC, a per-code-point lower/upper/lower round trip standing in for the case fold, dotless `ı` kept, NFC); differences from `key.rs` are listed at the function. `folders.test.ts`.
- F3: a refusal about the account (`QuotaExceeded`, `AccountNotActive`, `FreeSpaceFloor`, `SessionCapReached`) ends the selection: no further file is taken, held files are dropped, the selection row carries the error and "N of M files uploaded · K not uploaded", no row per file, the `FileList` is released (`selections.svelte.ts` `failWith` override, `dropHeld`). `service.refusals.test.ts` "ends a 1,000-file selection at the first 507…".
- F5: `stopTaking` releases the selection's list when nothing of it is held. F6: a selection with refused files ends `failed` with "N files were not uploaded; each is listed with its reason." (`closeIfEnded`); `service.refusals.test.ts` "ends failed with the count of files not uploaded, not done". F11: `unfinished()` shared by `failAllActive` and `suspend`.
