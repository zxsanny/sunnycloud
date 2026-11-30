# Batch 150, loop 1: AZ-3939, AZ-3945

**Batch**: 150
**Tasks**: AZ-3939_transfer_service_small_path, AZ-3945_thumbnail_polling
**Date**: 2026-11-30
**Tracker**: AZ-3939, AZ-3945 → In Testing after the commit (read back)
**Last cumulative review**: batches 146-148 (due after batch 151)

Two parallel workers, each starting with a gap analysis against the MVP web app (gap tables in each spec's Status
section). Batch 99 had listed AZ-3939 as partial (folder upload, the 200 in-flight cap, small-batch cancel) and
AZ-3945 as "done as replaced": the owner replaced thumbnail polling with pushed `ThumbState` frames on 2026-11-20
(roadmap 5C/D5), and the spec still described polling.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-3939 | Done | `service.selection.test.ts`, `service.refusals.test.ts`, `folders.test.ts`, `dropTree.test.ts`, `FilesPage.upload.test.ts`; browser `transfer-small`, `transfer-errors`, `transfer-folders`, `transfer-perf` (10,000 and 100,000 files) PASS in Chromium and Firefox | PT-16-4's 1.5 GB whole-browser bound NOT-RUN (no sampler); Firefox has no `File` count (heap snapshot is Chromium-only); the empty-folder drop is scripted (Playwright cannot drop a folder from disk) |
| AZ-3945 | Done (spec amended) | `thumbStates.test.ts`, `Thumb.test.ts`; browser `thumbnails.spec.ts` (IT-16-15 pushed form, AC-2 hidden tab, AC-4 reduced motion) | none |

## What was built

- **AZ-3939**: folder upload (pick with `webkitdirectory`, drop with a full `readEntries` walk; folders created once,
  parents first; an existing folder is reused by the server's name key, a file of that name refuses it), the 200
  in-flight `File` cap with lazy reading of the `FileList` (each pick re-keys its input), whole-selection cancel with
  no commit after a late stage, a selection row in the transfers panel ("N of M files"), account-wide refusals ending
  the selection in one failed row; a pre-existing stall fixed (staging stopped when the staged cap was below the batch
  size). Contract `transfer_service.md` 1.1.0.
- **AZ-3945**: spec amended to the pushed form with its source; no product code was missing; tests for every AC.
  The stale polling text in `components/16_web_app/description.md`, `tests.md` IT-16-15, the E-26 epic and
  `transfer_service.md:132` amended.

## Code Review Verdict

`reviews/batch_150_loop1_review.md`: FAIL (2 High, 2 Medium, 7 Low), all within the auto-fix matrix; one fix round
(each Bug fix with a test that fails on the old code), then PASS_WITH_WARNINGS.

## Decisions

F3's handling, applied by the parent as safe to accept unread (reversible, standard, nothing lost: the user uploads
again): an account-wide refusal (quota, account not active, free-space floor, session cap) ends the selection in one
failed row and takes no further files; errors about one file keep their own rows.

## Test Suite

- Web unit (vitest): 77 files, 997 PASS; svelte-check 942 files, 0 errors; eslint clean; prettier clean outside the
  stray `src/web/src/target/` cache (batch 149 report).
- Browser, profile `web`: the first full run (before the fixes) 132 PASS, 8 FAIL, all in the new specs (Chromium
  hides request bodies from `postDataJSON()` unless the request is routed; a quota notice read after a later upload;
  a "broken" PNG libvips could still render; `unroute` before releasing held routes; Firefox crashing on
  `evaluateAll`, gotcha `firefox-page-crashes-on-evaluateall.md`). Narrowed rerun of the five specs: 27 PASS, 1 FAIL
  (the `evaluateAll` crash, then fixed). Final full run: 142 PASS, 2 NOT-RUN (FT-P-79 step 3 server half, backlog
  `version-gate-update-url-config`), 0 FAIL.
- CI-parity: web steps one by one PASS (eslint, prettier outside the stray cache, svelte-check, vitest 997, a scratch
  `--outDir` build with `src/web/dist` untouched, generated client unchanged, `bun audit` none); `check-pinning`,
  `check-licence`, `check-no-sql-now`, `check-db-gates` PASS. Not rerun: the Rust legs (`rust-lint.sh`, coverage,
  feature legs), because this batch changes no Rust, Cargo or migration file and batch 149 ran them on the same Rust
  tree. Still failing and outside this batch: `check-audit-sql.sh` on the migration of commit `d073345` (batch 149
  report).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Merging into an existing folder of the same name (by name key) on folder upload; a file of that name refuses the folder | AZ-3939 AC-6 | Built so; contract 1.1.0 states it | unclear (owner may confirm the merge) |
| 2 | Selection row says "N files", not the mockup's "N small files" (files are read lazily) | AZ-3939 AC-8 | Spec amended | clear |
| 3 | PT-16-4 at 100,000 files is judged on the JS heap against the 3 GB line; the owner's 1.5 GB whole-browser bound has no sampler | AZ-3939 AC-5 | NOT-RUN with reason | unclear (a whole-browser sampler is a harness task) |
| 4 | The AC-5 example "a PDF with a poster thumbnail" cannot exist (no PDF jobs; PDF maps to no preview) | AZ-3945 AC-5 | Tested with HEIC and a PDF that stays "No preview" | clear |
| 5 | AC-4 cannot keep a real item pending (jobs finish in seconds): the test holds the state request, then lets the real answer through | AZ-3945 AC-4 | Kept; a worker-pause e2e-ctl action is the heavier alternative | clear |

## Commit

`[AZ-3939] [AZ-3945] Web folder upload, in-flight cap, pushed thumbnail states`. Body: one line + `Loop: 1`.

## Next

Cumulative review of batches 149-151 after the next batch; next ready web tasks (AZ-3947 render mode, now unblocked).
