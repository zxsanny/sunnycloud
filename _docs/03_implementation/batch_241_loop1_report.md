# Batch Report

**Batch**: 241
**Tasks**: AZ-4678_web_shared_with_me
**Date**: 2026-12-17
**Tracker**: In Testing with this commit
**Last cumulative review**: batches 237-239

1. "Shared with me" lists what others share: name, owner, access, date. The actions are open, download and leave.
2. A shared folder opens like one's own, with previews, players, downloads and live updates. Its path starts at the shared folder.
3. When the share ends, the open page says so, shows nothing of it any more and leads back to the list.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4678_web_shared_with_me | Done | `web/src/lib/{api,files,realtime,shares,transfer}`, `web/src/app/{realtime,routes}.ts`, `web/src/pages/{SharedWithMePage,FilesPage}.svelte`, `web/src/pages/files`, `web/src/pages/shell/nav.ts` | 2 new files, 1 split off, 5 adapted | None |

## AC Coverage

| AC | Test |
|----|------|
| AC-1 (browse) | `SharedWithMe.test.ts`, "the list and browsing"; `service.download.test.ts`, "reads a file of a share" |
| AC-2 (viewer) | `SharedWithMe.test.ts`, "what a viewer may do" |
| AC-3 (ended) | `SharedWithMe.test.ts`, "live updates and the end of a share"; `client.shared.test.ts`; `frames.shared.test.ts` with the bytes of the server |

## Discovered during implementation

- A change pushed while a listing is read again could be lost. Own folders had this too. Fixed for both.
- An editor is offered the same as a viewer until AZ-4679.
- Looked at in Chromium, light and dark, at 1200 and 375 px, with a stand-in server.

## Deliberate breaks

35 rules were removed one at a time. 34 were caught. The last one, files dropped by a viewer, showed a test that could not fail; it was
corrected and catches the break now.

## Code Review Verdict: PASS
`reviews/batch_241_loop1_review.md`.

## Test Suite

Only the web app changed (and a comment in the file of frame bytes that Rust reads), so the Rust jobs of CI were not repeated
here. They passed for batch 240 an hour before, and CI runs them on the push. Passed on 2026-12-17:

- web: typecheck, lint, 1,190 unit tests, 7 browser specs, build, client drift, audit;
- the pinning and licence gates, the script tests, and the 11 Rust tests of the frames.

The step that installs Chromium's system packages needs `sudo`, which this session does not have; the steps after it ran on their
own.

## Commit

`[AZ-4678] Sharing: the pages of what others share`
