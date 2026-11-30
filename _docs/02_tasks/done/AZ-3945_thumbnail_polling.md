# Thumbnails: pushed states and placeholders

> **Amended 2026-11-30 (batch 150) by the owner decision of 2026-11-20**: pushed `ThumbState` frames over the realtime channel replace the 2 s polling (roadmap 5C, decision D5; contract `_docs/02_document/contracts/11_http_api/realtime.md`; `_docs/03_implementation/batch_99_loop1_report.md` row "AZ-3945 thumbnails: done as replaced" and Discovered #1; `_docs/03_implementation/implementation_completeness_loop1_report.md:29` "Amend the specs"; rule `coderule.md` "No polling between a server and its clients"). Every AC keeps its intent; "poll every `web.thumb_poll_interval`" became "pushed frames, with one catch-up request on first load and after a reconnect". The file name keeps its old slug so links stay valid.

**Task**: AZ-3945_thumbnail_polling
**Name**: Thumbnail states, pushed
**Description**: Show each listing item's thumbnail by state (ready image, pending skeleton, failed or none type icon); states arrive as pushed `ThumbState` frames, REST asks only on first load and as the catch-up after a reconnect
**Complexity**: 2 points
**Dependencies**: AZ-3938_file_browser, AZ-3950_playwright_web_harness, AZ-3826_media_gaps_spike, AZ-3844_thumbnail_states_derived_opener, AZ-3830_share_media_handlers
**Component**: 16 web_app (Svelte SPA)
**Tracker**: AZ-3945
**Epic**: AZ-3632 (E-26)
**Ref**: E-26/c15

## Dependencies

### Document Dependencies
- `_docs/02_document/contracts/16_web_app/api_client.md` — client wrapper, produced by E-26/c06.
- `_docs/02_document/contracts/08_media_jobs/derived_access.md` — thumbnail states and derived reads, produced by E-18.
- `_docs/02_document/contracts/11_http_api/realtime.md` — the `ThumbState` frame (0x22), `Change.thumb`, and the client procedure (first load, catch-up after a reconnect).

## Problem

Thumbnails appear seconds after an upload (AC-10, FT-P-20). The page must show progress without a reload and without a request storm, must cause no thumbnail traffic in hidden tabs, and must show a clear placeholder for items that never get a thumbnail (ADR-009).

## Outcome

- Listing rows and grid tiles show the state of each item (DESIGN §5 Thumbnails; mockup `ui_mockups/web-files.html`, "Folder" and "Photo grid": "Preview pending", "No preview").
- A state change reaches the page as a pushed frame; ready replaces the placeholder in place. REST asks for states only on first load of a page of the listing and once after a reconnect, each time in one request for all the hashes it needs. No timer asks the server.

## Scope

### Included
- States `pending` (skeleton pulse, stopped under reduced motion), `ready` (image from the thumbnail route, rounded, cover), `failed` and `none` (type icon on the sunken surface, never asked again).
- Pushed `ThumbState` frames (and the `thumb` of a `Change` frame) set the state; one `POST /thumbnail-states` for the previewable files of a page on first load, and one for the still pending hashes after a reconnect (realtime.md, open question 1). A file that appears live is pending until its frame comes, with no request. No timer, no `web.thumb_poll_interval`; a hidden tab keeps its socket and applies frames, and sends no thumbnail-state request.
- Grid tiles with the same states.

### Excluded
- The listing itself (E-26/c08); public-share thumbnails (the public page shows the original per `renderMode`).

## Acceptance Criteria

**AC-1: Pending items turn ready by pushed frames (AC-10, IT-16-15, FT-P-20)** *(amended 2026-11-20)*
Given a listing with pending, ready, failed and none items (DS-03), and files uploaded while the page is open
When their preview jobs finish
Then the ready state arrives as a pushed frame and replaces the skeleton without a reload; the page sends no thumbnail-state request for it; REST asks only on first load (one request for all previewable files of the page) and once after a reconnect (one request for all still pending hashes)

**AC-2: No thumbnail traffic while hidden** *(amended 2026-11-20)*
Given pending items
When the tab is hidden and shown again
Then no thumbnail-state request is sent while hidden or on becoming visible; a state pushed while hidden is applied and shown on return

**AC-3: Failed and none get a placeholder**
Given failed and none items
When they are shown
Then each shows its type icon with "No preview" and is never asked for again (not in the catch-up request)

**AC-4: Pending look and reduced motion**
Given a pending item, and the reduced-motion preference set
When it is shown
Then it shows the skeleton with "Preview pending"; with reduced motion the pulse is still

**AC-5: Only thumbnail images are images (AC-47 cross-check)**
Given a ready item of a non-allowlisted type (for example a PDF with a poster thumbnail) and an HTML file
When rows and tiles render
Then images come only from the thumbnail route, and the HTML file's content is never placed in an image or frame

## Non-Functional Requirements

**Performance**
- One state request per page of the listing on first load and one per reconnect; no timer requests; none while hidden.

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1, AC-2 | Page with a fake socket and fake timers, visible then hidden, a pushed frame while hidden | No state request in 40 s of timers, visible or hidden, nor on return; the pushed state shows |
| AC-1 | First load and catch-up | One request for all previewable files of a page; one for the pending hashes after a reconnect |
| AC-3 | State-to-view mapping | Failed and none never in the catch-up request |

## Blackbox Tests

Playwright against the real stack with the config mock (harness E-26/c19a).

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1..AC-3 | Real uploads (a decodable PNG, a broken PNG, a PDF, an HTML file); a second tab uploads while the first is hidden | IT-16-15; FT-P-20 (web half), pushed form | Ready by frame with no state request, placeholders, nothing while hidden or on return | AC-10 |
| AC-4 | Reduced motion | Skeleton | Pulse stops | |
| AC-5 | PDF and HTML items | Rendered rows and tiles | Images only from the thumbnail route | AC-47 |

## Constraints

- One state request covers all the hashes it needs (first load: the page's previewable files; catch-up: the pending ones); the request body follows the thumbnail-states operation as fixed by E-18/c01 (content hashes).

## Risks & Mitigation

**Risk 1: Request storm in big folders**
- *Risk*: asking for every pending item separately in a 10,000-item folder.
- *Mitigation*: no polling at all; one batched request per page on first load and one per reconnect (AC-1).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The thumbnail-states request body (node ids or content hashes) is open (`api_v1_surface.md` open point 6, settled by E-18/c01) | E-18/c01 | settled: `content_hashes` (`src/lib/api/client.ts`) | Medium |
| Video tiles show a duration chip (DESIGN §5), but the listing carries no duration field | E-13 and E-18 owners | open | Low |

## Status (batch 150, 2026-11-30)

Spec amended to the pushed form (header note above), then a gap analysis of every amended AC and scope item against the web app, and only the missing parts built. The worker ran no tests: the parent runs vitest and the `web` Playwright profile after the join. No product code was missing; every gap was a test.

| AC / scope item | Existed before | Built now |
|---|---|---|
| Pending, ready, failed, none in list rows (scope, AC-3) | `src/web/src/pages/files/Thumb.svelte:15` (state by content hash, unknown looks pending), `:29` ready `<img>` from `thumbnailUrl(…, 'small')`, rounded, `object-cover`, `:44` skeleton + "Preview pending", `:47` type icon + "No preview" on `bg-sunken`; unit `pages/files/previews.test.ts` (ready, pending, failed / no job / PDF, broken image) | Browser leg `tests/e2e/thumbnails.spec.ts` "IT-16-15 pushed form" on the real worker: a decodable PNG turns ready, a broken PNG fails, PDF and HTML show "No preview" |
| Grid tiles with the same states (scope) | `pages/files/FileGrid.svelte:67` uses the same `Thumb`; unit `previews.test.ts` "shows the same states on photo grid tiles" (ready and pending only) | Unit `pages/files/Thumb.test.ts` "grid tiles show the same states as rows" (all four, icon present); browser: the same IT-16-15 case in the photo grid |
| AC-1 ready by pushed frame, no reload, no request | `src/web/src/lib/realtime/client.svelte.ts:201` → `src/web/src/app/realtime.ts:76` → `lib/files/folder.svelte.ts:164` `setThumbState`; `Change.thumb` at `app/realtime.ts:19`; `folder.svelte.ts:208` `expectPreview` (a live row is pending, no request); unit `app/realtime.test.ts` "turns a skeleton into an image when a ThumbState frame arrives"; suite acceptance `tests/e2e/tests/web-live.spec.ts` "(1)" (no request in a second session while thumbnails turn ready) | Unit `lib/files/thumbStates.test.ts` "a file that appears live"; browser IT-16-15: zero `POST /thumbnail-states` from upload to ready (sockets counted, so a reconnect's catch-up cannot hide in it) |
| AC-1 one request for many items (first load, catch-up) | `folder.svelte.ts:240` `loadThumbStates` (one per page), `:219` `refreshPendingThumbs` (pending only), called once per reconnect at `client.svelte.ts:253`; unit `previews.test.ts` "asks for the thumbnail states once per page", `app/realtime.test.ts` "asks once for the pending previews" (one hash) | Unit `thumbStates.test.ts`: 60 files in one request; the catch-up asks once for the two pending hashes among ready, failed, none and PDF, and applies the answer |
| AC-2 no thumbnail traffic hidden, nothing on return | No timer and no `visibilitychange` listener anywhere in `src/web/src` (grep); no test | Unit `Thumb.test.ts` "asks nothing while visible or hidden…" (fake timers, 20 s visible + 20 s hidden, a frame pushed while hidden shows, nothing in 5 s after the return while a second item is still pending, so a return catch-up would have had a hash to ask for; review F7); browser "AC-2 pushed form" (hidden page via the Page Visibility API, a second tab uploads twice: before and after the return; review F7: a `routeWebSocket` on the watched page drops one file's `ThumbState` frame, so that file stays pending across the return) |
| AC-3 failed and none never asked again | `refreshPendingThumbs` filters on `pending` (`folder.svelte.ts:219`); no test | Unit `thumbStates.test.ts` "sends nothing when no preview is pending" |
| AC-4 pending look, pulse still under reduced motion | `src/web/src/lib/ui/Skeleton.svelte:6` `animate-pulse-soft … motion-reduce:animate-none`; "Preview pending" tested; reduced motion untested (batch 99 report) | Unit `Thumb.test.ts` (the class, list and grid); browser "AC-4" in Chromium and Firefox: computed `animation-name` is not `none`, then `none` with `emulateMedia({ reducedMotion: 'reduce' })`, rows and tiles; the held state request then lets ready replace the skeleton in place |
| AC-5 images only from the thumbnail route; HTML never in an image or frame | `Thumb.svelte:32` (only `thumbnailUrl`), `previewKind` gives PDF and HTML `none` (`lib/files/preview.ts:8`); unit "video as its poster … no video, frame or object" | Unit `Thumb.test.ts` AC-5, list and grid: a ready HEIC (not on the inline allowlist) shows the thumbnail route, PDF and HTML stay "No preview" even when a pushed state says ready, no `iframe/object/embed/video/audio`; browser IT-16-15: every image in the files region matches the thumbnail route, the HTML file's script never ran |

NOT RUN by this worker (parent runs them): all the tests above. Known limits: the AC-4 browser leg holds the reopened page's `POST /thumbnail-states` (a delay; the server's own answer is then let through) to keep a real item in the pending look, because a real preview job on the test stack finishes in seconds; the hidden tab is simulated by overriding `document.visibilityState` (Playwright has no way to hide a headless page).

Findings:
- The spec's AC-5 example "a PDF with a poster thumbnail" does not exist: 08 plans no PDF jobs (`src/components/03_transfer/src/sniff.rs:1` lists the job types), and `previewKind` maps PDF to `none`, so a PDF shows "No preview" even if a state said ready. The non-allowlisted type with a thumbnail is HEIC (also QuickTime, Matroska); tested as such.
- The polling text outside this task's files, `_docs/02_document/components/16_web_app/tests.md` IT-16-15 (200 ms interval, "resumes on visible") and `_docs/02_document/epics/E-26_web_app.md:123,131` (`web.thumb_poll_interval`, "poll pending items"), was amended to the pushed form by the parent in batch 150.
- First browser run (batch 150): libvips rendered a PNG with random pixel data as a ready black thumbnail, so the "broken" file is now a PNG cut inside its IHDR (the decoder answers Corrupt, a permanent failure); and removing a `page.route` lets the browser side continue a held request by itself, so the AC-4 case now releases its held request before the unroute.
