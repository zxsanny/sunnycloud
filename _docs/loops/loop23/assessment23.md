# Feature assessment — loop 23

loop: 23
feature: office-editors
rounds: 1
verdict: COMPLETE for text and code files; Excel and Word are queued (AZ-4771 to AZ-4777)
report_of_round: 1

## Round 1

**Date**: 2026-12-23

Tests: R = `22_live_edit/src/room/tests.rs`, T = `22_live_edit/tests/text.rs`, L = `lib/live/liveFile.test.ts`, E = `pages/files/SharedEditing.test.ts`, B = `tests/ui/editor.ui.spec.ts`, P = `server/tests/pipeline_live_edit.rs`, S = `smoke23.mjs`.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S13 | Several people edit one text file | covered | R, T, L, P, S |
| S3 | The file changed elsewhere while it was open | covered | R; a conflict copy and a notice |
| S4 | The network drops, or a save fails | covered | L, R, S |
| S5 | Closing with changes that were not sent | covered | E |
| S6, S7 | Not text, or over 2 MB | covered | T, E, S |
| S9 | A person who may only view | covered | R, L, S |
| S10 | Hostile content, and hostile edits | covered | T (`an_edit_brings_text_and_nothing_else`), B, S |
| S11 | The editor code cannot be loaded | covered | E |
| D1 | Colours for code, as in Notepad++ | covered | `languages.test.ts`, B, S |
| D2 | A restart or a crash of the server | covered | R, P, S |
| D3 | The file goes to the trash while it is edited | covered | S |
| S1, S2, S8 | Word and Excel files | queued | AZ-4771 to AZ-4777 |
| S12 | Old Office formats | out-of-scope | scenarios.md |

## Independent review

One read-only agent read the whole change and found 12 defects (1 critical, 4 high, 5 medium, 2 low). All are fixed in
5b7091f4. The critical one: `yrs` decodes nested lists by calling itself, so one 2 MB edit could have ended the server
process. `wire.rs` now checks every edit before `yrs` sees it. The local deploy showed one more: the Caddy files did not let
the new sockets through.

Accepted: an editor of a file can still make its room restart with an edit whose parts wait for each other in a circle.
Nobody loses a confirmed edit, and such a person can also delete the text.

### Not walked
none
