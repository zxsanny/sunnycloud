# Feature assessment — loop 1 (text editor)

loop: 1
feature: text-editor
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-14
**Implement pass**: batch `_docs/03_implementation/batch_AZ-4635_loop1_report.md`
**Verdict**: COMPLETE — 9 covered / 2 out-of-scope / 0 gap-clear / 0 gap-unclear

One defect against AC-83 was found while walking the failure cases and fixed in the same task before this verdict
(S6): a session that ended while editing redirected to sign-in and dropped the unsaved text.

### Coverage matrix

Tests and code are under `src/web/src/`.

| id | scenario | status | evidence | source |
|----|----------|--------|----------|--------|
| S1 | A text file is clicked in the list | covered | AC-83; `TextEditor.test.ts` opens from the list; `pages/FilesPage.svelte` `open` | intake |
| S2 | The file is empty | covered | AC-83; `TextEditor.test.ts` closes at once (empty file); `lib/files/textFile.ts` `openText` | assess-round-1 |
| S3 | Save, then save again | covered | AC-83; `TextEditor.test.ts` Ctrl+S; `TextEditor.svelte` `save` | assess-round-1 |
| S4 | The file changed elsewhere meanwhile | covered | AC-83; `saves.test.ts` conflict copy, `TextEditor.test.ts`; `lib/transfer/saves.ts` | intake |
| S5 | The save fails or its answer is lost | covered | AC-83; `saves.test.ts` same commit ID and refusal; `lib/transfer/saves.ts` | intake |
| S6 | The session ends while there is unsaved text | covered | AC-83; `handleApiError.test.ts` keeps the page; `app/handleApiError.ts`, `lib/router` `leaveBlocked` | assess-round-1 |
| S7 | Close, Escape, Back or closing the tab with unsaved text | covered | AC-83; `TextEditor.test.ts`; `TextEditor.svelte`, `lib/router` `guardLeave` | intake |
| S8 | The file is too large or not UTF-8, or grows past 2 MiB while edited | covered | AC-83; `TextEditor.test.ts`, `saves.test.ts`; `openText`, `TransferService.saveFile` | intake |
| S9 | An image or video, or an HTML, SVG, XML or JavaScript file, is clicked | covered | AC-83, AC-47; `textFile.test.ts`; `opensInEditor` | intake |
| S10 | Creating files, highlighting, find and replace, share pages, vault files, other clients | out-of-scope | spec `## Excluded` (AZ-4635) | intake |
| S11 | Getting back the text a save replaced | out-of-scope | spec `## Flagged concerns`: version history is out of scope | intake |

### Gaps that need a decision (gap-unclear)

none

### Gaps that are clear (gap-clear)

none

### Not walked

- The file renamed or moved to trash elsewhere while open: the server writes to the file the edit started from
  (`contracts/03_transfer/commit_service.md`); not exercised from the web app.
- Live list updates after a session ended and the user signed in again in another tab: restarted when the editor
  closes; no test.

### Harness gaps

- `_docs/02_task_plans/text-editor/scenarios.md` is absent: the spec was written without the scenario walk.
