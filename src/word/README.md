# Word engine

Turns a Word file into the shared state people edit together, and a shared state back into the file. It runs as the `word` engine of the Office process (`_docs/02_document/contracts/22_live_edit/office_process.md`), one process for each open file, on Bun. The web app uses `word.ts` too, for edits that outlived their room, so these files use nothing that only Bun has.

The document engine is [`@betteroffice/docx`](https://github.com/openooxml/betteroffice) (Apache-2.0). It writes edited paragraphs and keeps the others, but in some files it writes everything anew and drops what it does not know. So every save goes through three steps:

1. `repair.ts` puts back what the engine left out: untouched paragraphs, table settings, page breaks, pictures and paragraph settings nobody changed.
2. `content.ts` opens the saved file again and compares it with the shared state: text, looks, breaks, pictures.
3. `untouched.ts` looks for anything of the original that nobody touched and that is missing.

A difference in step 2 or 3 refuses the save.

## What it answers

| Question | Kind | Bytes | Answer |
|---|---|---|---|
| Open | 1 | the file | nothing |
| Save | 2 | - | the file as it is now |
| State | 16 | - | the shared state as it is now; the first time it tries one save, so a file that cannot be saved is refused at once |
| Follow | 17 | a state and the edits since, each behind its length | nothing; in place of the first State, for a room that was there before |
| Edit | 18 | an edit of a person | nothing; one that is no edit of this document ends the process |

`room.ts` holds the live copy. `build.ts` makes `dist/`: one script and the WASM files, which is what the image has.

## Known refusals

An edit of this kind makes every later save fail until it is undone, so the editor must not offer it:

- A link over text of a tracked change (the engine writes it without its address), or over a content control inside a paragraph.
- A change of a table: rows, columns, widths, colours, joined cells. Text in cells, new tables and deleting a whole table are fine.
- Another style for a paragraph whose old style centred it: the shared state keeps the old alignment. Set the alignment together with the style.
- A comment added to, changed or resolved in a file that already has comments.
- A new section, and joining paragraphs across an embedded document (`w:altChunk`).
- Characters XML cannot hold, such as U+0001. The browser has to leave them out of typed and pasted text.

Depending on the file:

- Typing in a paragraph with `w:ptab`, `w:customXml`, `w:smartTag` or `w:permStart`, where the engine drops it.
- Text with effects such as glow, in files with elements of a foreign namespace.
- Files with CDATA text are not opened, for the engine does not read it.

Two things the engine does and people see: Enter inside the last paragraph of a section copies the end of the section. In an edited paragraph a field of the format the engine does not know, outside the lists above, can still be lost without a word.

## Size

Time grows with the document: 3,000 paragraphs take about 5 s to open, 12,000 about 20 s. The JavaScript engine collects garbage late; `BUN_JSC_forceRAMSize=300000000`, which `src/office/src/engine.rs` sets, keeps 3,000 paragraphs below 600 MB instead of 1 GB, at the same speed.

## Commands

`bun install`, `bun run typecheck`, `bun test`, `bun run build`. Before a new version of the engine: `bun tests/random_edits.ts 60 <files>` on a folder of real documents.
