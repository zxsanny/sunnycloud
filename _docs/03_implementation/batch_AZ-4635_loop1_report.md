# Batch AZ-4635 (loop 1, branch loop/1-text-editor): the web app edits text files

Named by ticket, not by number: this loop runs in its own worktree while the main session numbers its batches.

| Ticket | Verdict | Remaining |
|---|---|---|
| AZ-4635 web text editor | built | real-browser check at the smoke step |

## What was built

- `lib/files/textFile.ts`: which names open in the editor, decode (UTF-8 only, byte-order mark and CRLF remembered), encode, open the current revision (2 MiB limit).
- `lib/transfer/saves.ts`: one save = staged upload + batch commit of one with `base_revision`; `TransferService.saveFile`.
- `pages/files/TextEditor.svelte`: the dialog (Save, Ctrl/Cmd+S, unsaved-changes guard on Close, tab close and Back).
- `lib/router`: `guardLeave`, so that Back/Forward cannot drop unsaved text.

## Acceptance criteria

| AC | Code | Test |
|---|---|---|
| 1 open in editor | `FilesPage.open`, `opensInEditor` | `TextEditor.test.ts`, `textFile.test.ts` |
| 2 CRLF and byte-order mark kept | `decodeText`, `encodeText` | `textFile.test.ts` |
| 3 changed elsewhere | `Saves`, engine `base_revision` / `conflict_copy` | `saves.test.ts`, `TextEditor.test.ts` |
| 4 too large or not text | `openText` | `textFile.test.ts`, `TextEditor.test.ts` |
| 5 unsaved changes ask first | `TextEditor`, `guardLeave` | `TextEditor.test.ts` |
| 6 failed save keeps the text | `Saves`, `TextEditor` | `saves.test.ts`, `TextEditor.test.ts` |

## Checks

`src/web/ci/web-ci.sh`: passed. 91 test files, 1146 tests; 1148 after the session-end fix (typecheck, lint and unit tests re-run); lint, typecheck, production build, licence notices, OpenAPI drift, generated client, `bun audit`.

Smoke walk in Chromium: 8 of 8 passed (`_docs/loops/loop01/smoke01.md`). The browser suites that were edited for this change (`src/web/tests/e2e/harness/`, `tests/e2e/tests/smoke.spec.ts`) did not run to the edited lines: `src/web` needs a stack another checkout holds, and `tests/e2e` stops earlier on stale selectors.

## Code Review Verdict

PASS_WITH_WARNINGS. One Low: the dialog cannot be closed while a save is stalled.

Found and fixed during review: a second save hung if the Worker failed to start; `.html`, `.xml`, `.svg` and `.js` had been listed as text, against AC-47.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | HTML, XML, SVG and JavaScript are text too, but AC-47 treats them as active content | AC-47, AC-83 | they stay download-only; the owner may widen the list | clear |
| 2 | A file with mixed line endings cannot keep each one in a textarea | AC-83 | written with CRLF once edited; lone CR becomes LF | clear |
| 3 | The browser's Back button left the page and dropped unsaved text | AC-83 (leaving the page asks) | router guard holds the address and the editor asks | clear |
| 4 | A session that ended while editing redirected to sign-in and dropped the unsaved text | AC-83 (never discarded without asking) | the page stays, the notice says to sign in in another tab and save; fixed | clear |
