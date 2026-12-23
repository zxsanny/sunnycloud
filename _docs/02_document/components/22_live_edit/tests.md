# 22 Live edit: tests

| What | Where |
|---|---|
| Merging, size limit, byte-order mark and CRLF | `src/components/22_live_edit/tests/text.rs` |
| Joining, confirming after the journal, saving, retry, rights, restart, changes from outside | `src/components/22_live_edit/src/room/tests.rs` |
| Two people, a killed server, a stranger and an ended share, over real sockets and the real database | `src/server/tests/pipeline_live_edit.rs` |
| Three people on one workbook, undo, moved places, refusals | `src/excel/src/tests.rs` |
| The browser's side | `lib/live/sheet/*.test.ts` (workbooks, with the real engine), `liveFile.test.ts`, `TextEditor.test.ts`, `editor.ui.spec.ts` |
