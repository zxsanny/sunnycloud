# Open and edit Excel and Word files inside a vault

**Task**: AZ-4937_vault_office_editing
**Name**: Open and edit Excel and Word files inside a vault
**Description**: Excel and Word files of an open vault open in the editors of the Files page and are saved back encrypted. All of it happens in the browser.
**Complexity**: 8 points
**Dependencies**: None
**Component**: 16 web_app
**Tracker**: AZ-4937
**Epic**: none

## Problem
A click on a file in an open vault only downloaded it (owner, 2026-12-27: "what's about opening xlsx and docx inside the vaults?").

## Decision
- **Only in the browser** (owner, 2026-12-27, "Yes, build it"; ADR-025). The vault Worker decrypts the file, a room on the page plays the server's part for the same editors, and every save is encrypted and stored as the next version.
- Refused: sending the readable file to the server for the time of the edit. The promise of the vault would end there.
- Edits that are not saved are not kept anywhere but on the page: it saves after 5 quiet seconds, and asks before it is left.
- At most 10 MiB, as on the Files page. Text files of a vault are still only downloaded.

## Acceptance Criteria
**AC-1**: An `.xlsx` and a `.docx` in a vault open, are edited, saved, and open again with the edit.
**AC-2**: No request holds readable content or a readable name.
**AC-3**: A file changed elsewhere meanwhile is not overwritten in silence: a conflict copy is made. A save whose answer was lost makes none.
**AC-4**: A failed save keeps the edits on the screen; closing with unsaved edits asks first.
**AC-5**: A person who may only view a shared vault can look and not save.
**AC-6**: A file the engine cannot save without loss is refused, as on the Files page.

## Tests
`src/web/src/lib/live/room/room.test.ts`, `src/web/src/lib/vault/editing.test.ts`, `src/web/src/lib/transfer/saves.test.ts`, `src/excel/src/check.rs`; in Chromium under the release CSP `src/web/tests/ui/vaultOffice.ui.spec.ts`.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| The decrypted file is parsed by two third-party engines in the page | outside review of the vault (N20), question 8 of `review_package.md` | open | High |
| The room on the page never shortens its list of edits and has no time limit for an undo, which the server's has | accepted: one person, and undo goes back from the last edit | open | Low |
