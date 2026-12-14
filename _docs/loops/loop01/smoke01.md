# Loop 1 smoke — text editor

LOCAL_URL: http://localhost:18800 (isolated acceptance stack, `_docs/04_deploy/acceptance.md`; sign in with the mock IdP)
Branch: loop/1-text-editor

## Checks

- [x] 1. Upload `notes.txt` (CRLF, byte-order mark) and click its name: the editor shows the text (AC-83)
- [x] 2. Change it and Save: after a reload the new text is there, CRLF and the byte-order mark are kept (AC-83)
- [x] 3. Save over a change made in a second tab: the editor says so and a conflict copy appears (AC-83)
- [x] 4. With unsaved text, Escape and the browser's Back ask; Discard leaves the stored file as it was (AC-83)
- [x] 5. A 3 MiB `.log` and a binary `.txt` are not opened and offer the download (AC-83)
- [x] 6. With the session gone, Save keeps the page and the text; after signing in in another tab, Save works (AC-83)
- [x] 7. An `.html` file still downloads and an image still opens in the viewer (AC-47, regression)
- [x] 8. A file name with markup shows as text and nothing runs (regression)

## Agent walk

Headless Chromium (Playwright 1.65.0 of `tests/e2e`; no browser tool of the host was used: the walk needs a fresh
profile and file uploads) against the stack built from `18ca876`, 2026-12-14.

| Check | Result | Observed |
|---|---|---|
| 1 | PASS | the editor opened with the two lines, Save off |
| 2 | PASS | after a reload the new text; the stored 20 bytes keep the byte-order mark and CRLF; Ctrl+S saved |
| 3 | PASS | the notice showed; the list holds `notes (conflict copy 2026-12-14 17-01 web).txt` |
| 4 | PASS | asked on Escape and on Back, the address held; Discard left the stored text |
| 5 | PASS | both refused with the reason; the downloads are 3,145,728 and 5 bytes |
| 6 | PASS | cookies cleared: page and text stayed, saved after signing in in another tab |
| 7 | PASS | `page.html` downloaded with no dialog; the image opened in the viewer |
| 8 | PASS | name and content shown as text, no script dialog |

Console: only the 401 answers that check 6 provokes.

Outside these checks: `tests/e2e` (`bun run test`) reported 12 passed, 6 failed, 48 not run. The failures are stale
selectors, not this change: two file inputs since folder upload (AZ-3939) in five tests, two "Admin" texts in one.
Written to `_docs/_process_leftovers/2026-12-14_stale-browser-smoke-suite.md`.

## For the operator

none
