---
kind: queue-item
order: 100
source: owner in chat, 2026-12-27 ("what's about opening xlsx and docx inside the vaults?")
origin: owner
severity: medium
depends_on: []
status: blocked
blocked_on: the owner's yes to variant A
created: 2026-12-27
scanned: 2026-12-27
---
# Open and edit Excel and Word files inside a vault

## Problem
A click on a file in an open vault only downloads it (`src/web/src/pages/vault/OpenVault.svelte:104`). To edit a workbook or a
document a person downloads it, edits it elsewhere and adds it again. ADR-025 leaves vault files out of the shared editing rooms,
because the server cannot read them. Nothing is broken: this was never built.

## Outcome
Excel and Word files of an open vault open in the same editors as on the Files page, and are saved back encrypted. One person at a
time. The server never gets the readable file.

## Decision
- **A (proposed): only in the browser.** The vault Worker decrypts the file, the editor works on a copy in the page, and the saved
  file is encrypted and uploaded as a new revision. The pieces exist: `Sheets.save` in the browser build of the Excel engine
  (`src/excel/src/web.rs:429`), and `open` / `save` of `src/word/src/word.ts`, which the web app may use (`src/word/README.md`).
  Read in the code, not tried.
- **B (the owner's idea, 2026-12-27; not proposed): the page sends the readable file to the server**, which edits it in temporary
  storage and sends it back to be encrypted. It could reuse the rooms, but the server then sees the content while it is edited, which
  breaks the promise of the vault, also towards somebody who broke into the server.

## Code sections
`src/web/src/pages/vault/`, `src/web/src/lib/vault/` (decrypt to memory; replace the content of an entry, today only adding exists),
`src/web/src/lib/live/{sheet,word}` and `src/web/src/pages/files/{LiveDialog,SheetEditor,WordEditor}.svelte` (they expect a room),
`src/excel/src/web.rs` (its constructor takes the state of a room).

## Acceptance checks
- An `.xlsx` and a `.docx` in a vault open, are edited, saved, and open again with the edit; downloaded, they open in Excel and Word.
- No request holds readable content or a readable name (looked at in the browser's network log in a test).
- A file changed elsewhere meanwhile is not overwritten in silence. A failed save keeps the edits on the screen.
- A person who may only view a shared vault can look and not save. Locking the vault with unsaved edits asks first.
- A file the engine cannot save without loss is refused, as on the Files page.

## Open questions for the design
Whether unsaved edits survive a closed tab (kept encrypted, or lost after a warning); the size limit in the browser's memory.

## Constraints
The outside review of the vault (N20) has to cover it. ADR-025 gets a line about editing in the browser.
