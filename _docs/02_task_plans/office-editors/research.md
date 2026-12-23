# Research: free editors for docx, xlsx and text (2026-12-23)

Question: is there a free tool that fits, can be extended and can look like our app, or do we write our own?

## What a candidate has to pass

1. Free licence compatible with AGPL-3.0.
2. Runs under our Content-Security-Policy (`deploy/compose/csp.txt`): no eval, no inline style, no other host.
3. Works without React or Vue, so the toolbar and dialogs are ours (Svelte, our design tokens).
4. A save keeps what the editor does not understand: charts, comments, validation, macros.
5. Maintained, with more than a handful of users.

## Documents (.docx)

| Candidate | Licence | Adoption (registries, 2026-12-23) | Verdict |
|---|---|---|---|
| `@docx-editor.dev/core` 2.46.0 | Apache-2.0 (`pro`, `editor-api`, `docx-to-pdf`, `telemetry` are not free and are not needed) | 649 stars, 1.2 M downloads a month, 25 contributors | **Best fit.** Engine without a framework; draws pages in the DOM; first in document-to-PDF fidelity in an independent benchmark (neurotic_docx_bench 2026-12, whose author also ranks a tool of their own) |
| SuperDoc 2.42.0 | AGPL-3.0, but it depends on `@superdoc/docx-engine`, which is proprietary | 1,190 stars, 1.7 M, 64 contributors | **Out**: the licence of its engine. Also brings Vue, Pinia and Konva |
| `@betteroffice/docx` 0.7.1 | Apache-2.0 | 455 stars, 1.1 M, 39 contributors | 25 MB of WASM for editing; open defects that lose tracked deletions on save (3441, 3446) |
| `@stll/folio-core` 0.104.0 | Apache-2.0 | 41 stars, 0.6 M, 9 contributors | Good design, small project |
| EdenText | AGPL-3.0 | 703 stars | Svelte 5, but a whole application, not a library; beta |
| Tiptap | MIT | large | Its docx import and export are paid |
| ONLYOFFICE, Collabora | AGPL / MPL | large | A separate server with 2 to 4 GB of memory and its own look; not "basic simple" and hard to restyle |

## Spreadsheets (.xlsx)

| Candidate | Licence | Adoption | Verdict |
|---|---|---|---|
| `@betteroffice/xlsx` 0.7.1 | Apache-2.0 | 455 stars, 1.2 M, 39 contributors | **Best fit.** Rust engine as WASM; formulas, undo, styles, painting on a canvas; untouched parts are kept; the interface is ours |
| IronCalc 0.9.1 | MIT or Apache-2.0 | 4,337 stars, 0.9 M, 76 contributors | Strong engine; the ready interface is React. What its xlsx writer drops was not measured |
| Univer 1.6.3 | Apache-2.0 | 32,738 stars | xlsx import and export are in the paid part |
| FortuneSheet 1.0.4 | MIT | 3,761 stars | React; last release November 2025 |
| x-spreadsheet, exceljs, SheetJS on npm | MIT / Apache-2.0 | large | No release since 2021 to 2023 |
| sheetline, sumline, open-xlsx-editor, universal-sheet, dimarborda | MIT | 0 to 3 stars, 1 or 2 people | Too new to trust with people's files |

## Text

CodeMirror 6 (MIT): line numbers, search, colouring, large files. It adds a `<style>` element, which our policy blocks;
inside a shadow root it uses constructed style sheets and works.

## Measured here

Prototype: Vite 8.3.8 build served with the exact policy of `csp.txt`, Chromium headless 1254. Files made with openpyxl
and python-docx (chart, picture, comment, validation, conditional formats, frozen panes, link, header, lists, table,
Ukrainian text) and one sample from BetterOffice.

| Check | docx-editor.dev core | BetterOffice xlsx |
|---|---|---|
| Policy violations, requests to other hosts | 0 | 0 |
| Save with no change | No part lost; XML written anew, same elements | Byte for byte the same parts |
| Save after an edit | No part lost, same element counts | No part lost; chart, comment, validation, conditional formats, link, frozen panes kept; totals recalculated |
| Speed | 13 pages: save 0.2 s. 130 pages: save 0.4 s, a key 50 to 170 ms | 20,000 rows by 12 columns: open 1.4 s, edit 9 ms, scroll 3 ms, save 0.6 s |
| Limit found | 3,000 paragraphs, saved while pages were still being laid out: 19 s | Colour scales and the picture were not painted, and a chart without stored values is empty; all three stay in the file |
| Download, compressed | about 0.5 MB of script plus fonts | about 2.8 MB of WASM |

Both load only when such a file is opened. All 44 packages in the tree are MIT, Apache-2.0, OFL, Zlib or GUST.

A second run on 19 workbooks and 9 documents from other projects' test sets, with one data-loss defect found in the
spreadsheet engine: `decisions.md` D3 and D4.

Not checked: Firefox and Safari, phones, crafted files, opening the results in Word
or Excel, SuperDoc and IronCalc in the prototype.

## What our own code still has to do

- A toolbar, formula line, grid selection, keyboard and accessibility for the spreadsheet: the engine only paints.
- A toolbar for the document.
- Saving files over 2 MiB: `saveFile` carries only one staged upload
  (`_docs/02_document/contracts/16_web_app/transfer_service.md:105`).
- The build scan (`src/web/tests/support/bundleScan.ts`) refuses every address in a script. The engines name XML
  namespaces, and BetterOffice has a fallback to `cdn.jsdelivr.net` for fonts, which our policy blocks and which must
  be turned off.

## Second survey: open-source Rust engines for editing on our server (2026-12-23)

The owner wants the engines on the server and several people in one file. Sources: crates.io, GitHub search by topic and
stars, and the source of five projects. "Read" below means from their code and documents, not from a run here.

| Project | Covers | Licence, age, people | Several people in one file | Verdict |
|---|---|---|---|---|
| BetterOffice 0.7.1 | docx, xlsx | Apache-2.0; 455 stars; one main author, 8 or more others | Built in (Yrs) for both. In a shared workbook it refuses inserting or deleting rows and columns and changing the sheet list | **Leading**: the only one measured on real files here |
| OpenCalc (CasualOffice) | xlsx, ods | Apache-2.0; alpha; since 2026-08; 31 stars; one author wrote 329 of 336 commits | Its server holds the workbook, orders edits and writes the file; row and column inserts are among the ordered operations (read) | Best sharing design found, for spreadsheets; loses file content on an edited save (`decisions.md` D13). Known open (its `docs/96`): some formulas and sheet extensions do not follow an inserted row |
| OpenDoc (CasualOffice) | docx, odt | Apache-2.0; pre-release; since 2026-07; 56 stars; one author | "Experimental"; the relay only orders changes and never holds the document | Not run here. Would need our own server part |
| Scriptor | docx | MIT or Apache-2.0; since 2026-09; 15 stars; two commits published | axum server on Loro; tables are not shared with a person who joins | Too early |
| WordCraft, GridCraft (ArtCraft) | docx; xlsx | MIT or Apache-2.0; 19,609 and 8,337 stars; alpha; since 2026-10 | None; listed as future work in both | Out for shared editing |
| IronCalc 0.9.1 | xlsx | MIT or Apache-2.0; 4,337 stars; since 2023 | Not checked | What its xlsx writer drops was not measured |
| ibisOffice | docx, xlsx | AGPL-3.0 or a paid licence; 807 stars; since 2026-10; one author; takes no pull requests | Only "with the server edition"; no server or collaboration component is in the public repository | Out: the part we need was not found in the open source |
| LogiSheets, Formualizer | xlsx | MIT; Apache-2.0 | Not checked | Formula and data engines first |
| umya-spreadsheet, docx-rs, rust_xlsxwriter, calamine | files only | MIT and Apache-2.0 | No | File libraries, not editors |

Text on a Rust server: `yrs` 0.28.2 (2.5 M downloads in 90 days, MIT) with `y-codemirror.next` 0.3.6 (MIT) on the page.
Rustpad (MIT, 4,096 stars) proves the pattern of a small Rust server with a shared text, but its library
`operational-transform` has had no release since 2022.

No project of this list is older than three years except IronCalc and LogiSheets, and none calls itself finished.

## BetterOffice run natively on this machine (2026-12-23)

Source 6f987ad plus the six-line fix, release build without link-time optimisation, the 28 sample files, six files at a time.
OpenCalc was run later: `decisions.md` D13. OpenDoc was **not** run.

| Check | Workbooks (18 of 19; the first tab of the other is a chart) | Documents (9) |
|---|---|---|
| Open | 1 to 190 ms | 5 to 75 ms |
| Memory for one open file | 5 to 37 MB; 6 to 103 MB in shared mode | 14 to 25 MB; up to 193 MB with the pages laid out |
| One edit | about 1 ms or less | with page layout: median 1 to 42 ms on 5 to 30 pages, peaks to 0.7 s; about 0.5 s on 49 pages with many floating pictures |
| What the page must receive | 8 to 170 KB for a screen, before compression | 13 KB to 1 MB for a key; 1 to 97 KB with gzip |
| Save | under 90 ms | 27 to 240 ms |
| Two people at once | Same result for everyone and both edits kept, in all 18 | Typing in one paragraph while the other splits it: both kept, all other text unchanged, in the 5 documents with text in the body. The other 4 hold only tables, which this test did not edit |

Limits found:

- Shared mode refuses to insert or delete rows and columns. Opened as one ordinary document it inserted a row in 14 of 18
  workbooks and refused, with a message, in 4 (three with pivot tables, one with a drawing).
- In an earlier run, splitting a paragraph that holds a bookmark made the save of `28-sct-section-props.docx` fail as
  "Unsupported". No file was written, so nothing was damaged, but the edits could not be saved.
