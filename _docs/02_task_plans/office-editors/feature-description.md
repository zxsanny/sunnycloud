# Live editing of text, Excel and Word files

## Problem
Text files are edited by one person in a plain text box; Word and Excel files can only be downloaded. The owner wants simple editors for
all three, code highlighting, and several people in one file, "like google" (2026-12-23).

## Behaviour
A person opens a file and edits it. Everyone who has it open sees the changes. Typing never waits for the network. The server merges,
owns and saves the file. Decisions: `decisions.md` (D2, D3, D5 to D9, D11 to D13). Measurements: `research.md`.

## Scenarios
`scenarios.md` S1 to S11 and S13. S12, vault files and the phone and desktop apps are excluded. New empty files are made by loop 27
(`src/web/src/pages/files/newItem.ts`, `blankOffice.ts`): reuse it.

## Fit decisions
- Real-time editing leaves "Out of scope" (`_docs/00_problem/acceptance_criteria.md`), and ADR-005 gets a successor ADR: whole-file
  uploads keep last-write-wins with conflict copies; an open live file is one writer with one base revision.
- Live editing gets its own WebSocket route; the existing realtime channel keeps its 1,024-byte limit.
- Office files are parsed on the server only in a separate process without network or credentials (ADR-009).
- AC-83 widens to `html`, `svg`, `xml` and `js` as source text. They are never run or rendered; AC-47 stays.
- No polling: all live state is pushed.

## Work, in order

| # | Task | Points | Needs |
|---|------|--------|-------|
| 1 | Proof: ordered Excel edits with several unconfirmed edits, formulas, columns, sheets, undo per person; Word saves after paragraph splits with bookmarks | 5 | - |
| 2 | ADR, acceptance criteria and the wire contract of live editing | 3 | 1 |
| 3 | Live editing route and rooms: sign-in, view or edit rights, limits, who is here | 5 | 2 |
| 4 | Room saves: one revision, quiet period, last one leaves, outside change, encrypted journal | 5 | 3 |
| 5 | Shared text on the server (yrs) | 3 | 3, 4 |
| 6 | Web text editor: CodeMirror, live changes and other people's cursors | 5 | 5 |
| 7 | Highlighting by file type, `.cmd` and `.bat`, HTML, SVG, XML and JS as source | 3 | 6 |
| 8 | Separate process for office files, with the save check that no part is lost | 5 | 4 |
| 9 | Shared Excel on the server: order, moved rows, undo per person | 5 | 1, 8 |
| 10 | Excel in the browser: engine in a worker, painted grid | 5 | 9 |
| 11 | Excel editing: cells, selection, formula line, toolbar, keyboard | 5 | 10 |
| 12 | Shared Word on the server, with a trial save during editing | 5 | 1, 8 |
| 13 | Word in the browser: pages, typing, selection | 5 | 12 |
| 14 | Word toolbar and other people's cursors | 5 | 13 |

Stop rule: if task 1 fails for Excel or Word, that engine goes back to `decisions.md` before its tasks 9 to 14 start.
Text (tasks 3 to 7) does not depend on the engines, only on the contract.
