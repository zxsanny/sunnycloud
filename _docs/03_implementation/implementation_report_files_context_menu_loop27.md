# Implementation report — loop 27, AZ-4762

Two batches: the menu of the selected entries (share and download for several), and the menu of the empty space (new
documents and folders), which the owner added while the loop ran.

- **Download**: the vault's zip writer moved to `lib/transfer` and serves both. `zipEngine.ts` reads the folders, then
  each file through the verified read that single downloads use (`verifiedRead.ts`).
- **Share**: `ItemPeople` holds one or several items; the dialog is the same one.
- **Menus**: `MenuPopup.svelte` places, moves in and closes both; `ContextMenu.svelte` and `NewItemMenu.svelte` hold items.
- **New items**: one dialog (`NewItemDialog.svelte`) for the menu and the "New folder" button. `blankOffice.ts` writes the
  blank Word and Excel files; they go to the server with `transfer.saveFile`, now also without a base revision.

Review (by the author): PASS. Found and fixed: a menu that closed before its action ran lost the items; a download
cancelled at the last moment was still saved; the focus was lost when the menu closed by itself; a late scroll event
closed a menu the keyboard had just opened.

CI-parity: PASS for what the change touches (`src/web` only): lint, typecheck, 1477 unit tests, 15 browser specs, `bun
audit`, production build. The blank files were also opened, changed and saved with python-docx 1.2.0 and openpyxl 3.1.5.
NOT RUN: Word and Excel themselves (not on this computer); the Rust legs, coverage and the client drift check (no Rust or
API change); the merge gate covers them.

## Discovered during implementation
| Scenario | Handling | |
|----------|----------|-|
| The bundle check refuses addresses of other hosts; the Office format uses such addresses as names | allowed by prefix in `bundleScan.ts`: never requested | clear |
| The region of the files page was only as high as its list | it fills the page, so drops work there too | clear |
| The server gives a taken name a longer one instead of refusing | the dialog refuses a name among the loaded items; beyond them the server's rule holds | clear |
