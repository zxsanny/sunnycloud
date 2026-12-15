# Batch Report

**Batch**: 228
**Tasks**: AZ-3671_pipeline_web_transfer
**Date**: 2026-12-15
**Tracker**: AZ-3671 In Testing with this commit
**Last cumulative review**: batches 207-227

The flow itself was already in production (file browser, `TransferService`, Worker, WASM core). This batch is its proof in a
real browser with no server stack, in the form the owner chose (2026-12-02 direction: no infrastructure or
integration-layer tests): `bun run test:ui` in `src/web`, also a step of the `web` CI job.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3671_pipeline_web_transfer | Done | `src/web/tests/ui/` (2), `playwright.ui.config.ts`, `package.json`, `README.md`, `ci/web-ci.sh`, `ci.yml` | 6 browser specs | heap and other browsers not run |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 drop, upload, list | Pass at 12 MiB | one batch of 20, six blocks, 2 to 4 lanes, 21 listed. Heap bound not measured |
| AC-2 resume after a reload | Pass at 20 MiB | the same file resends at most 10 MiB in its old session; a changed file ends that session and sends all ten blocks |
| AC-3 thumbnails | Pass | placeholder, then the thumbnail on the pushed state frame, no page reload (the product pushes; the spec text says poll) |
| AC-4 verified download | Pass | "verified" label and the full file; a flipped byte is refused and leaves no file |
| AC-5 every operation has a caller | Waived | a source-scanning test; the owner chose browser behaviour (recorded in the spec, 2026-12-15) |

## Code Review Verdict: PASS_WITH_WARNINGS

Test code only. Two Low findings, both fixed here: the resume spec's count cancelled itself out (now blocks received minus
ten), and the changed-file spec checked only the message (now also the ended session and the full resend).

## Test Suite

CI-parity: PASS on 2026-12-15: all steps of `src/web/ci/web-ci.sh` on the merged tree (1148 unit tests, 6 browser specs,
production build, licences, API drift, `bun audit`); after the two spec fixes lint, typecheck and the 6 browser specs
again. No Rust file changed since `6ba57ea`, whose CI run is green.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The page keeps a file's handle (not its bytes) until the upload ends, because Retry needs it (`queue.svelte.ts:113`, `:434`); the contract says none is kept after hand-off (`transfer_service.md:120`, `:178`) | AZ-3940 AC-5 | change the contract text to what the product does, or move the kept handle into the Worker | unclear: changes a contract rule; asked as part of OPERATOR_TODO D47 |

## Commit

`[AZ-3671] Web transfer path: specs tightened, task closed`
