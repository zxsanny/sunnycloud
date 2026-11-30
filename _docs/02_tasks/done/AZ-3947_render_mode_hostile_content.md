# `renderMode`, hostile-content rendering and no-secrets-in-storage checks

**Task**: AZ-3947_render_mode_hostile_content
**Name**: renderMode and hostile-content checks
**Description**: The pure `renderMode` rule (inline only for seven media types, decided by the server's type), the file browser's open action that follows it, and the cross-page checks that hostile names never run as markup and no secret lands in browser storage
**Complexity**: 2 points
**Dependencies**: AZ-3935_spa_scaffold, AZ-3936_sign_in_setup_pages, AZ-3938_file_browser, AZ-3939_transfer_service_small_path, AZ-3941_resume_edit_detection, AZ-3950_playwright_web_harness
**Component**: 16 web_app (Svelte SPA)
**Tracker**: AZ-3947
**Epic**: AZ-3632 (E-26)
**Ref**: E-26/c17

## Dependencies

### Document Dependencies
- `_docs/02_document/contracts/16_web_app/transfer_service.md` — `download` used by the open action's download offer, produced by E-26/c09.

## Problem

Users upload anything, including HTML, SVG with script and polyglots. The server serves non-allowlisted types as attachments with `nosniff` and a sandbox CSP (AC-47); the page must never put them in an image, video, frame or object either (defence in depth), and must decide by the server's media type, never by the file name. File names and server texts are untrusted, and no secret may be written to browser storage (ST-16-2).

## Outcome

- `renderMode(mediaType)` returns `inline` only for `image/jpeg`, `image/png`, `image/gif`, `image/webp`, `image/avif`, `video/mp4`, `video/webm` (case and parameters normalised); everything else, including an empty string, is `attachment`.
- Opening a file from the file browser shows allowlisted types inline and offers a download for all others.
- Hostile names and texts render as text across the signed-in pages; storage holds no secret.

## Scope

### Included
- The `renderMode` function (used also by the public share page, E-26/c13).
- The file browser's open action: inline view for `inline`, a download offer through `TransferService.download` for `attachment`.
- Checks: IT-16-1; IT-16-2 file-browser half; ST-16-1 for the listing, transfers panel and app notices; ST-16-2 after sign-in, upload and resume.

### Excluded
- Share-link halves of IT-16-2, ST-16-1 and ST-16-2 (E-26/c13); the `{@html}` lint rule itself (E-26/c06).

## Acceptance Criteria

**AC-1: The allowlist rule (AC-47, IT-16-1)**
Given the media types `image/jpeg`, `image/png`, `image/gif`, `image/webp`, `image/avif`, `video/mp4`, `video/webm`, `IMAGE/PNG`, `image/png; charset=binary`, `image/svg+xml`, `text/html`, `application/xml`, `text/javascript`, `application/pdf`, `application/octet-stream` and the empty string
When `renderMode` is applied
Then the seven types and the uppercase and parameter variants give `inline`, and every other value gives `attachment`

**AC-2: Hostile files never render inline (AC-47, IT-16-2 file-browser half, NFT-SEC-19)**
Given the hostile uploads of DS-17 and controls jpg, png, webp, gif and mp4
When each is opened from the file browser in Chromium, Firefox and WebKit
Then html, svg with script, xml, js, pdf and the GIF89a/HTML polyglot get a download offer only, a DOM observer sees no image, video, frame, object or `srcdoc` created for them, the script sentinel stays unset, and the controls show inline

**AC-3: The server's type decides (G-10 narrowed)**
Given a file named `x.png` that the server serves as `text/html`
When it is opened
Then it gets a download offer only

**AC-4: Untrusted text stays text (ST-16-1)**
Given file names and server error texts containing `<img src=x onerror=…>`, `"><script>`, bidi override characters and 255-character strings
When they appear in the listing, the transfers panel and the app notices
Then they render as plain text with 0 script executions, and the source has 0 `{@html}` uses (lint)

**AC-5: No secrets in storage (ST-16-2)**
Given sentinels for the session value and a device user code
When the user signs in, uploads and resumes a file, and `localStorage`, `sessionStorage`, IndexedDB and Cache Storage are dumped
Then 0 sentinels are found, and with storage blocked the same run works with no uncaught storage exception

## Non-Functional Requirements

**Compatibility**
- Checks run in Chromium, Firefox and WebKit; WebKit is used only for these inline checks (environment.md).

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | `renderMode` table from IT-16-1 | Exact outputs |
| AC-3 | Open action given a name and a server type that disagree | Decision by server type only |

## Blackbox Tests

Playwright against the real stack (harness E-26/c19a).

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-2, AC-3 | DS-17 uploaded; controls | IT-16-2 (file-browser half); FT-N-11; FT-P-39 (controls) | Download only; 0 executions; controls inline | AC-47, NFT-SEC-19 |
| AC-4 | Hostile names and error texts | ST-16-1 (listing, panel, notices) | Text only | AC-47 |
| AC-5 | Sentinels; storage blocked | ST-16-2 (sign-in, upload, resume) | 0 sentinels; app works | AC-58 |

## Constraints

- The page uses the server's media type only; no sniffing and no file-name rule (16 §2).

## Risks & Mitigation

**Risk 1: A later page renders content without the rule**
- *Risk*: a new view embeds content directly.
- *Mitigation*: every inline view goes through `renderMode`; IT-16-2's DOM observer runs over every page that shows content.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The file browser's open/preview view is not drawn in the approved mockups; AC-2 needs it | Owner (design) | open | Low |
| G-10 (inline eligibility by declared type, sniffing or name) is narrowed to the server's declared type here; the owner gap stays open for the server side | Owner | open | Low |

## Status (batch 151, 2026-11-30)

Gap analysis against the MVP web app, then only the missing parts built (worker of batch 151; tests not run by the worker, the parent runs vitest and the `web` Playwright profile after the join). Line numbers of "Existed before" are of commit 2d88604.

| AC / scope item | Existed before | Built now |
|---|---|---|
| `renderMode`: seven types inline, case and parameters normalised, everything else (empty included) `attachment` (AC-1, IT-16-1) | `src/web/src/lib/files/renderMode.ts:16`; unit `renderMode.test.ts` (the IT-16-1 table plus `image/heic`, `null`, `undefined`); used by the share page `pages/share/ShareView.svelte:24` and the viewer rule `lib/files/preview.ts:36` | nothing |
| Open action: inline view for `inline`, download offer for `attachment` (scope) | `pages/files/NameLink.svelte:11` (viewable only through `lightboxSource`, server media type and thumbnail state), `:31` plain `<a download>` to the content route; `Lightbox.svelte:86` (only a server-made preview or an allowlisted original in an `<img>`, no video, frame or object); unit `previews.test.ts:275` (pdf, html, svg, `x.png` served as `text/html`: link only, no dialog, no image, no frame) | nothing in the source (see finding 1) |
| The server's type decides, not the name (AC-3, unit) | `previews.test.ts:275` (`x.png` as `text/html`) | `pages/files/NameLink.test.ts`: image names served as html, untyped, xml, js, pdf, svg are download links that never call the opener; markup names served as an allowlisted image open the viewer |
| Hostile files in a real browser: DS-17 html, svg with script, svg `onload`, xml, js, pdf, GIF89a/HTML polyglot; controls jpg, png, webp, gif (AC-2, IT-16-2 file-browser half, FT-N-11, FT-P-39; AC-3 browser) | none (thumbnails.spec.ts checked "only thumbnail images are images" for pdf and html in the listing only) | `tests/e2e/render-hostile.spec.ts` "IT-16-2 file-browser half … @webkit": uploads the set, checks the server's type of each, clicks each hostile name (a download with the same bytes, no dialog), opens each control (viewer image of its content or preview), then the harness DOM observer (no element referring to a hostile node, no frame, object, embed, media or `srcdoc`), the script sentinel and `alert` counter at 0, no CSP violation, no page error. Chromium, Firefox, WebKit |
| MP4 control shows inline (AC-2) | unit only: `renderMode.test.ts` (`video/mp4` inline), `preview.test.ts` (poster of a ready video) | `render-hostile.spec.ts` "FT-P-39 MP4 control @webkit": `clip-compliant-front.mp4` from the web profile's media set (`tests/tools/gen_media.py`, generated by `tests/run.sh` into the results directory) uploaded through the picker; the server types it `video/mp4` (`renderMode` inline), the worker's poster arrives as the row's ready thumbnail, and the open action shows it in the viewer as the poster image with the "poster frame" line; no video, frame, object or `srcdoc` element, 0 script runs, 0 CSP violations, no page error. Chromium, Firefox, WebKit |
| Untrusted text in the listing (AC-4, ST-16-1) | `files-browse.spec.ts:199` "ST-16-1 browse half @webkit"; unit `FilesPage.test.ts:222`; `{@html}` lint `tests/lint-rules.test.ts:26` | nothing |
| Untrusted text in the transfers panel and the app notices (AC-4, ST-16-1) | none | `render-hostile.spec.ts` "ST-16-1 transfers panel and app notices @webkit": one pick per file (a multi-file pick is one selection row, transfer_service 1.1.0), markup names and a 255-character name in panel rows and listing as text, a bidi-override name refused by the server shown as text with its refusal, a hostile request id in the 500 notice, a hostile server text with a bidi override in the 426 notice; 0 `alert`, 0 dialogs, 0 CSP violations, no `img[src=x]`, `svg[onload]` or inline script |
| No secret in storage after sign-in, upload and resume (AC-5, ST-16-2) | invite token: `sign-in.spec.ts:227` (AC-7); setup token: `sign-in-first-run.spec.ts:126`; the resume record holds only the contract's members (`lib/transfer/resume.ts:66`) | `tests/e2e/render-storage.spec.ts` "ST-16-2 (AC-5)": sentinels are the HttpOnly session cookies, the invite, a device grant's user code (with and without the dash) and device code; a small upload, a large upload stopped by closing its tab (blocks held), resumed in a new tab through the banner's "Select file", the user code typed on `/device`; `localStorage`, `sessionStorage`, IndexedDB and Cache Storage dumped while the upload was stopped (the dump holds the resume record) and at the end: 0 sentinels. Chromium and Firefox |
| The same run with storage blocked (AC-5) | sign-in with storage and IndexedDB throwing `sign-in.spec.ts:383`; the view preference with `localStorage` throwing `files-browse.spec.ts` AC-6 | `render-storage.spec.ts` "ST-16-2 storage blocked": `localStorage`, `sessionStorage`, `indexedDB` and `caches` throw on the app origin; sign-in, a small and a large upload, the device page; the "Interrupted uploads cannot be resumed in this browser." notice instead of a resume; no page error |

Findings:
1. Scope says the open action offers `attachment` files "through `TransferService.download`". As built, the name of such a file is the browser's own download (`<a download>` on the content route, which the server serves as an attachment with `nosniff` and the sandbox CSP); the row menu's "Download" is the verified download through `TransferService.download` (`RowActions.svelte:48`). Moving the name to `TransferService.download` would open the Chromium save dialog on a name click and break the harness flows that click a name to get a browser download (`tests/e2e/harness/session.ts:45`, `harness.spec.ts:192`). Left as built; owner to confirm, or amend the scope line to "a download link; the row menu's Download is the checked path".
2. With storage blocked there is no resume: a large upload cannot keep its record, and the page says so (`lib/transfer/index.ts` `resume-unavailable` notice). AC-5's "the same run works" is read as: sign-in, uploads and the device page work, and the resume step is replaced by that notice.
