# Word engine

Turns a Word file into the shared state people edit together, and a shared state back into the file. It runs as the `word` engine of the Office process (`_docs/02_document/contracts/22_live_edit/office_process.md`), one process for each open file, on Bun.

The document engine is [`@betteroffice/docx`](https://github.com/openooxml/betteroffice) (Apache-2.0). It writes edited paragraphs and keeps the others, but in some files it writes everything anew and drops what it does not know. So every save goes through three steps:

1. `repair.ts` puts back what the engine left out: untouched paragraphs and table settings from the original, page breaks, details of pictures.
2. `content.ts` opens the saved file again and compares it with the shared state: text, looks, breaks.
3. `untouched.ts` looks for anything of the original that nobody touched and that is missing.

A difference in step 2 or 3 refuses the save. Nothing is lost silently.

## What it answers

| Question | Kind | Bytes | Answer |
|---|---|---|---|
| Open | 1 | the file | nothing |
| State | 16 | - | the shared state before the first edit; tries one save first, so a file that cannot be saved is refused at once |
| Write | 17 | a shared state | the file as this state has it |

It keeps the original between questions and no edits.

## Known refusals

- A link over text of a tracked change: the engine writes it without its address.
- A link over a content control inside a paragraph.
- Text with effects such as glow, in files with elements of a foreign namespace.

## Commands

`bun install`, `bun run typecheck`, `bun test`. Before a new version of the engine: `bun tests/random_edits.ts 60 <files>` on a folder of real documents.
