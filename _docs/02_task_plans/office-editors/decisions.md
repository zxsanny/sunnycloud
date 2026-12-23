# Design decisions: office-editors

## Applied without asking

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D1 | Text files open in CodeMirror 6 (MIT) inside a shadow root, in the same dialog and with the same save as today. The independent check would keep the plain text box; it has no line numbers, search or colouring | reversible: yes, web code only (`src/web/src/pages/files/TextEditor.svelte`); if wrong: nothing, the save path and its rules stay (AC-83); standard: a widely used library; critical resource: none named | Put the `<textarea>` back | 2026-12-23 |
| D6 | Highlighting by file type comes from CodeMirror's own language packages (MIT, 143 languages, each loaded when needed); colours are our design tokens on its `tok-*` classes. Measured under `csp.txt` with HTML, JS, CSS, XML, SVG and Python: 0 violations | reversible: yes, web code only; if wrong: wrong colours, the text is untouched; standard: the editor's own mechanism; critical resource: none named | Drop the language packages | 2026-12-23 |
| D2 | A file above 2 MiB is saved through the existing large upload with a base revision. Only web code changes: the server contract already takes `base_revision` at start and commit | reversible: yes; if wrong: a conflict copy, as today; standard: existing mechanism (`contracts/contracts/part2_tree_transfer_feed.md:86,91`); critical resource: none named | Refuse above 2 MiB again (`16_web_app/transfer_service.md:105`) | 2026-12-23 |

## Asked

Evidence shared by D3 and D4. Consumers: `src/web/src/lib/files/textFile.ts`, `src/web/src/pages/FilesPage.svelte:11,101,437`,
`SharedWithMePage.svelte:4,22,137`, `pages/files/access.svelte.ts:2,13`. Checks: AC-83 (`_docs/00_problem/acceptance_criteria.md:113`),
AC-47 (`:39`), `src/web/tests/support/bundleScan.ts:7` (needs an exact allow-list for the engine chunks).

**Safety check before every upload (part of every option of D3 and D4)**: compare the saved package with the opened one.
A part that is missing and is not on a short known list (`calcChain.xml`, folder entries) stops the save; the file on the
server stays as it was and the edited content can be downloaded. The reason is the loss measured under D4.

### D3: the engine for Word documents

**Needs attention because**: a faulty save damages a person's document, and they have no version history.

| | A: `@docx-editor.dev/core` + our toolbar | B: write our own |
|---|---|---|
| Reversible | yes: files stay standard docx | yes |
| If it is wrong | data loss in one file; the operator can restore within retention | the same, and more likely |
| Standard | existing library, Apache-2.0, pinned | own invention |
| Critical resource | none named | none named |
| Automation | by itself | by itself |

Measured: 10 documents opened, no text lost in an unedited save. An eleventh, with another document embedded as a chunk, was refused
as damaged and nothing was written.
SuperDoc is out: it depends on `@superdoc/docx-engine` 0.41.0, whose licence is proprietary (read 2026-12-23).

**Recommendation**: A, the simpler option. **Second opinion**: agrees.
**Outcome**: asked 2026-12-23, answer: "Use docx-editor"

### D4: the engine for spreadsheets

**Needs attention because**: as D3, and the independent check chose another mechanism.

| | A: `@betteroffice/xlsx` + our grid | B: our own small cell editor |
|---|---|---|
| Reversible | yes: files stay standard xlsx | yes |
| If it is wrong | data loss in one file | data loss in one file; stale totals |
| Standard | existing library, Apache-2.0, pinned | own invention (zip and XML splice) |
| What people get | formulas recalculate, styles, undo, search | values only; formula cells read-only; totals update in Excel |
| Cost | about 2.8 MB download on first open | small download |

Measured on the 19 workbooks the independent check collected; it had not tried this engine:

- Unedited save: every part identical in all 19.
- One cell edited in 18 (the first tab of the other is a chart): only that sheet, stored formula results, package lists and `calcChain.xml`
  (a cache Excel rebuilds) changed. In the 15 files a second reader could open, the only other cell it reported is an array
  formula, compared by object and not by value.
- **Defect**: a workbook whose text table is stored as `SharedStrings.xml` while its links say `sharedStrings.xml` loses the
  table on an edited save, so text cells lose their text, without a warning. Rare (old third-party writers). The safety check
  above stops that save. Reported 2026-12-23 with the owner's approval: https://github.com/openooxml/betteroffice/issues/3531

**Second round** (owner, 2026-12-23: "Can we extend better office? is it possible to fix bugs and make downloaded size less?
2.8mb is quite a lot"). Source: `openooxml/betteroffice` 6f987ad, Apache-2.0, Rust; it builds here in about a minute.

- *Fix*: the text-table defect is six added lines (`crates/xlsx-parse/src/xml.rs`, `find_part`: part names compared without case).
  The engine's 557 parser tests pass with it, and the workbook keeps its text table byte for byte. Of the 18 edited
  sample files, 17 are identical to the published engine's output; the other is the one the fix concerns.
- *Upkeep upstream*: a report that an edited table header made Excel repair the file (2835) was closed in four days;
  checked fixed in a build of the current source.
- *Size of the download*:

| Build | gzip | brotli |
|---|---|---|
| Published, full (the 2.8 MB of the first round) | 2.83 MB | 2.01 MB |
| Published, small variant: `initWasm(undefined, {png: false})`; leaves out picture export and peer snapshots | 2.53 MB | **1.81 MB** |
| Our build, for size, with the fix | 2.24 MB | 1.64 MB |

Brotli needs files compressed at build time and `precompressed` on `file_server` (`deploy/compose/Caddyfile:74`); today Caddy
compresses on the fly with zstd or gzip. Our size build opens a 20,000-row sheet in 2.1 s against 1.3 s for a speed build.

**C: the engine on our server** (owner, 2026-12-23: "should that be webassembly? can it be on the server?"): possible, the
engine is Rust. Not tested. Loses because every edit and scroll waits on the network, each open workbook holds server
memory, and the server would parse untrusted files (today it only stores them).

**Recommendation**: A with the safety check: recalculated totals, and no file format code of our own.
**Second opinion**: differs: it would write B, because two other libraries it tried lost content.
**Outcome**: waiting. 2026-12-23 the owner asked what the 1.8 MB holds and whether a thin page with the engine on the server is possible (option C)

### D5: HTML, SVG, XML and JavaScript as editable text

**Needs attention because**: it changes the wording of AC-83 and a security check (`src/web/tests/e2e/render-hostile.spec.ts:203`).

| | A: open them as plain source text | B: download only, as today |
|---|---|---|
| Reversible | yes | yes |
| If it is wrong | script in the page, only if a later change rendered the text; the CSP blocks inline script | nothing |
| Standard | existing editor | as today |

The server would still send them as attachments (AC-47 unchanged).
**Recommendation**: A: the owner asked for "other text formats". **Second opinion**: not run (the question was not in its brief).
**Outcome**: asked 2026-12-23, answer: "Open as a source text. But editor could be smarter - like apply highlighting, in the same way as notepad++ do that" (D6)

## Third round: several people in one file, engines on the server (2026-12-23)

Owner: "several people editing same file would be possibly. So, I'd prefer to build that on the server ... I prefer to have
them all on the server". This replaces the outcomes of D3 and D4 and adds sharing to D1; D2, D5 and D6 stay. Survey and
measurements: `research.md`, last two sections. Independent review by a fresh Opus agent; its key claims were checked in the code.

### Follows from the owner's direction

| id | decided | why |
|----|---------|-----|
| D7 | The server holds the one live copy of an open file and is the only one that saves. It stores an ordinary revision on Save, after a quiet period, and when the last person leaves; a change from outside keeps today's conflict-copy rule (`publish_file.rs`, stale base) | One writer per file; the revision model stays |
| D8 | Each open office file has its own process without network and with a memory limit, as ADR-009 does for media; never inside the API. On the MVP host the decoder is a host process, not a container (`deploy/compose/compose.mvp.yml:1`), so isolation there needs its own task | Office files are untrusted input |
| D9 | Edits are written to an encrypted journal before they are acknowledged | A crash loses only what was not acknowledged |
| D10 | (replaced by D13) Spreadsheets: BetterOffice on the server in its ordinary mode; the page is a thin grid of ours. Its shared mode refuses row, column and sheet changes (`betteroffice-xlsx/src/authority.rs`, `is_structural_op`). Undo per person is ours to write: the engine has one common history (`xlsx-ops/src/undo.rs:83`) | An edit takes about 1 ms on the server |
| D11 | Text and code: CodeMirror stays the text box in the page, the shared text lives on the server in `yrs` | Highlighting and typing stay instant |
| D12 | Vault files are not co-edited | The server cannot read them |

Has to change with it: `acceptance_criteria.md:131` and ADR-005 (both call real-time editing out of scope); a second WebSocket
route, because today's accepts messages of at most 1,024 bytes (`contracts/11_http_api/realtime.md`).

### D3, asked again: where Word documents are laid out

| | A: a live copy in the browser, the server owns and saves | B: everything on the server |
|---|---|---|
| Typing | at once | waits for the server: median 1 to 42 ms plus the network, about 0.5 s a key on a 49-page document with many pictures |
| Download | about 6.9 MB, first time (the project's figure, not measured here) | small |
| Undo | own edits only (`docx-edit/src/undo.rs`) | to be written |
| Reversible | yes, files stay docx | yes |
| If it is wrong | A document reaches a state that cannot be saved; both options share this (bookmark case in `research.md`). Trial save during editing, the original kept, a warning at once | the same |

A heavy document stays slow with A too: the browser does the same page layout. A removes only the wait for the network.

**Recommendation**: A. **Second opinion**: agrees with A.
**Outcome**: asked 2026-12-23, answer: "yes, make it like google, and for excel as well". A for Word, and the same split for
spreadsheets (D13).

### D13: spreadsheets work the same way (owner, 2026-12-23)

A live copy in the browser; the server merges, owns and saves the file. Replaces the thin page of D10. D7, D8, D9 and D12 stay.

**Open: the engine.** BetterOffice's shared mode refuses row, column and sheet changes, so with live copies it cannot be used
for them as it is. OpenCalc is designed for this split (ordered edits, row inserts included), but it is alpha, almost all by
one author, and has an open defect where an insert that meets a delete leaves copies different (its COL-50). To be settled
by running it on the sample files.

**A way to keep BetterOffice, tested 2026-12-23**: every browser holds an ordinary copy (not the shared mode) and the server
puts all edits in one order. When another person's edit arrives, the browser undoes its own unconfirmed edits, applies the
arrived one and puts its own back, moved to the new rows. Run natively, in one process and without a network, on 19 workbooks:

- 13: an inserted row against a value typed at the same time, and an insert against a delete at the end of a summed range (the
  case of COL-50): the copies of both people and of the server were byte for byte the same after saving. Undo, apply and redo
  took 0 to 55 ms.
- 4: the engine refuses the row insert, shared or not (three with pivot tables, one with a drawing). The person sees a message.
- 1: the test put its formula into a table header, which the engine refuses; not a result about sharing.
- 1: the first tab is a chart.

Not tested: moving formulas that are still unconfirmed, several unconfirmed edits in a row, column and sheet changes, undo per
person, lost connections, the browser build.

**OpenCalc run on the same 19 workbooks**: two people's edits, with a row insert, ended the same in all 19, and an unedited save
was byte for byte the same. After one edited cell it writes the whole file anew and content is lost: `4-test-issue-880.xlsx` and `5-test-issue-877.xlsx` lost a picture, `17-LoadFileWithCustomSheetViews.xlsx` its 28 saved
sheet views, and `9-chart-sheet.xlsx` its chart sheet. One workbook took 7.2 s to save. Some smaller differences in the XML may be harmless
(empty cells, merged duplicate styles). OpenDoc: its build hit the time limit, so it was not run.

**Decided (D13, engine)**: BetterOffice in ordinary mode in the browser and on the server, with our own ordering of edits.
Reason: S2 (everything a person did not touch is still in the file) outranks a ready sharing protocol. Reversible: yes, files stay xlsx.
Undo per person is ours to write. The first task proves the points listed above as not tested, before any interface work.

D6 addition: CodeMirror's language list has no Windows batch files; `.cmd` and `.bat` need a small word-list highlighter of ours. PowerShell,
bash, SQL, YAML, TOML, INI and Markdown are covered. `html`, `htm`, `svg`, `xml` and `js` have to join `TEXT_EXTENSIONS`
(`src/web/src/lib/files/textFile.ts:9`), as D5 decided.

## Result of the proof (AZ-4764, 2026-12-23)
Test programs: `proof/excel_three_people.rs` (BetterOffice 6f987ad, built natively) and `proof/word_save.mjs` (npm `@betteroffice/docx` 0.7.1).

**Excel: passes, D13 stands.** Three simulated people, one server order, one edit under way per person, random delays, up to 40 rounds a
workbook. 17 of 18 workbooks gave a result: cells and saved files equal for everyone in every round, and no edit landed in another place
than its author saw. Edits were values, sums, rows and columns in and out, sheet renames. Adding a sheet was tested only in the earlier
two-copy run; removing a sheet was not tested.
What the Excel tasks must handle:
- An edit that changes nothing leaves no undo step (`"applied": false`). Counting it undoes somebody else's edit.
- Undo of one's own last cell edit was right in all but one case, or refused because the place was deleted or changed since. The wrong case is
  in `4-test-issue-880.xlsx`, which has `#REF!` formulas; the test retypes the old content, the likely cause. Restore the stored cell
  instead. Undo of row, column and sheet edits was not tested.
- `1-Book1.xlsx` gave no result: the engine accepted an edit and then refused the save, because a table heading no longer matched its
  caption. The server has to check that before it confirms the edit.
- Undoing a row delete at the edge of a picture left the picture one row taller (engine defect, `1-Book1.xlsx`).
- Row and column changes are refused in workbooks with pivot tables, and partly in some with drawings. The person has to be told.

**Word: passes only with the package's own save (`saveYrsDocx`).** The pure Rust save refuses a document with comments in its text, and
edits in paragraphs with some bookmarks, links, page breaks and form fields. `saveYrsDocx` is TypeScript around the Rust writer and runs without a browser;
BetterOffice's own server uses it (`apps/wopi/src/replica/engines.ts`). Typing and splitting in up to 25 paragraphs of 18 documents: 489
saves, none refused, slowest 1.3 s. Compared with the originals, 15 documents lost nothing; in `20-word-floats.docx` two saves of 50
lost a picture detail; `fidelity.docx` lost a text effect and an old-format fallback picture, `wordprocessingml-comprehensive.docx` some
text formatting, and one of its saves has changed text. Not examined further.
Consequence: the separate process for Word needs a JavaScript runtime (Bun) on the server. Text and Excel do not.
**Decided** (owner, 2026-12-23: "yes, use Bun. actually, use bun for the whole project"): that process runs Bun and saves with
`saveYrsDocx`. The other way, adding the missing cases to the Rust save, is dropped.

## The Word save program (AZ-4775, 2026-12-23)
`src/word`, on Bun; how it works and what it refuses: its `README.md`.
What the proof did not examine: the document library loses page breaks beside almost every edit next to one, details of pictures
in edited paragraphs, and in some files details everywhere (it then writes the whole text part anew). It says nothing about it.
**Decided**: the program puts these back itself, then reads the saved file again and compares, and refuses the save on a difference.
The preview 0.7.2 of the library (2026-12-20) still loses the page breaks, so waiting for an update does not help.
Measured on 23 documents with about 23,000 saves after random edits: outside links, only two test files built by hand refuse often, and
two more refused 2 of 266 saves. An independent review found that the first version undid changes of tables and pictures without a word
and could swap two pictures; now a change is saved or refused.
Opening takes 0.2 to 3 s, a save up to 1.5 s on a quiet machine. **Memory: a document of 3,000 paragraphs needs
about 590 MB** when Bun is told to collect garbage early, and 6,000 about 980 MB; so the `word` engine may take
1.5 GB, the others 768 MB.

## The Word pages (AZ-4776, AZ-4777, 2026-12-23)
The page has the same engine as the server and paints with the library's own page painter; the editor around it (cursor, keyboard, input
methods, toolbar) is ours, because the library's React editor would bring a second framework and its own look.
The first opening loads about 14 MB, not the 6.9 MB of D3: the engine that edits (9.6 MB) and the one that reads the file (4.0 MB) are two
WASM files. It happens once per version, only for docx files.
Typing costs 40 to 80 ms per letter in a small document and about 90 ms in one of 21 pages.
About 1,240 random edits over the 23 sample documents, each followed by a save: 5 saves refused, all in documents full of tracked changes and
special content.
Pictures come from the engine as `data:` addresses, which our security policy blocks. The page reads them as bytes, and the policy stays.
