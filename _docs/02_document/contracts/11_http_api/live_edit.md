# Contract: live editing — one open file, several people

**Component**: 11_http_api (socket), 22_live_edit (rooms, merging, saving, journal)
**Consumers**: web app
**Version**: 0.1.0 (protocol version in `Hello`: 1)
**Status**: draft. Text files and Excel workbooks (`.xlsx`, `.xlsm`); a workbook has its own payloads, see "A workbook"; a Word document (`.docx`) too, see "A Word document"
**Decision**: ADR-025

## Endpoint
| Who | Route |
|---|---|
| The owner of the file | `GET /api/v1/nodes/{id}/live` |
| A person the file, or a folder above it, is shared with; a team member for the team's files | `GET /api/v1/received-shares/{share_id}/nodes/{id}/live` |

A WebSocket upgrade with the session cookie. Before the upgrade, as on `/api/v1/realtime`: version gate, session (401), `Origin` equal to `public_url` (403), at most 8 live sockets per account on each of the two routes (429). After it, a refusal is a close code, because a browser cannot read the status of a refused upgrade.

**On the page (AZ-4937)**: for a workbook or a Word document of a vault the web app plays the server's part of this contract itself (`src/web/src/lib/live/room/`): the same frames, limits for Office files, save times and check for losses, but one person, no journal and no socket. `Confirmed` then means that the room on the page has the edit, not that it would survive the page.

## Limits
| What | Value |
|---|---|
| Message to the server | 2.5 MiB, so that a paste as large as the file limit fits |
| Office file, when opened | 10 MiB, and 256 MiB unpacked |
| Text file, when opened and as edited | 2 MiB of UTF-8. An edit that could pass it is refused with 4413; one that only deletes always passes |
| People in a room, rooms open in the process | 20, 64. At 64 the room that has been empty and saved the longest ends for a new one |
| No message for | 90 s closes with 4408; the client sends `Ping` every 30 s |

## Frames
Binary: one byte for the type, then the fields. Numbers are little-endian. `rest` is all remaining bytes.

| Type | Direction | Fields | Meaning |
|---|---|---|---|
| `Join` 0x01 | to server | `room_id` 16 bytes (zero: none), `rest` state vector | First message. With the id of the current room the answer holds only what is missing |
| `Edit` 0x02 | to server | `seq` u32, `rest` update | One edit. `seq` counts up in this socket. Only inserted text (LF line ends) and deletions in the root `text`, built on edits the room has; anything else closes with 1002 before it is decoded |
| `Cursor` 0x03 | to server | `rest` at most 256 bytes | Where the person's cursor is; opaque to the server |
| `Save` 0x04 | to server | - | Save now |
| `Ping` 0x05 | to server | - | Answered with `Pong` 0x2A |
| `Hello` 0x20 | to client | `protocol` u8, `person` u32, `may_edit` u8, `room_id` 16 bytes, `form` u8 (bit 0: the file starts with a byte-order mark, bit 1: its lines end in CRLF; 4: an Excel workbook, whose `Edit`, `State` and `Changed` carry its own payload; 8: a Word document) | Before anything else. The shared text has neither; a client that stores its text itself puts them back |
| `State` 0x21 | to client | `rest` update | Answer to `Join`. `Saved` follows at once when nothing is unsaved |
| `Changed` 0x22 | to client | `rest` update | An edit of somebody else |
| `Confirmed` 0x23 | to client | `seq` u32 | Every edit up to `seq` is in the journal |
| `Refused` 0x2B | to client | `seq` u32, `rest` why | Workbooks: this edit was not made, and the workbook is as before. `why` is a word, see "A workbook" |
| `Person` 0x24 | to client | `person` u32, `may_edit` u8, `rest` name | Somebody is in the room; sent for each one on joining |
| `PersonLeft` 0x25 | to client | `person` u32 | |
| `CursorOf` 0x26 | to client | `person` u32, `rest` | |
| `Saved` 0x27 | to client | `revision_id` 16 bytes, `copy` u8 | Everything confirmed so far is in this revision. `copy` 1: the file had changed outside, and that content is now a conflict copy |
| `SaveFailed` 0x28 | to client | `reason` u8: 1 no space, 2 the file is gone for good, 3 other, also a file in the trash, which can come back, 4 the new file would have lost a part of the old one | The edits stay in the room. 1 and 3 are tried again after 30 s; 4 after the next edit or `Save`, because the same content would be refused again |
| `Rights` 0x29 | to client | `may_edit` u8 | The share changed |

An `Edit` of a person who may only view is not applied; the server answers with `Rights` 0. Later edits of that page would build on the refused one, so the page takes a new copy of the text and offers the old one to copy.

## A workbook
There is one log of edits, and its order is the server's. Everybody holds the file and makes the edits of the log on it with the same code (`src/excel`), so all have the same workbook. A page shows its own edits at once, on top of the log; when another one arrives first, it takes them back, makes the arrived one and puts its own on top again, read anew.

| Payload | Bytes |
|---|---|
| State vector in `Join` | empty, or a u64: how many edits of the log the page has |
| `State` | u64: how many edits of the log the file has in it; f64: the time in its formulas, in days since the end of 1899 (UTC), the same for everybody as long as the room lives; u32 length + the file; then the edits after that, each behind its length as a u32. With an empty file these are only the ones the page lacks |
| `Edit` | u64: how many edits of the log its author had seen; the edit |
| `Changed` | the edit as the log has it |

An edit is JSON: `{"id": u64, "act": {"edit": …}}` or `{"id": u64, "act": {"undo": place in the log}}`. `id` is picked by its author, who knows by it after a lost connection whether the edit arrived. `edit` has a `type`: `cells`, `lines` (rows or columns in or out), `size`, `style`, `format`, `merge`, `addSheet`, `removeSheet`, `renameSheet`; the fields are those of `Edit` in `src/excel/src/edit.rs`.

- A page has one edit on its way at a time. The server reads it as it must be after the edits its author had not seen: the cell of a row moves with the row, references in a formula too.
- `Confirmed` means that the edit is the next one of the log for its author; the others get it as `Changed`.
- Before an edit is confirmed the server writes the file once, so what cannot be saved never gets into the log.
- Undo makes the workbook as if that edit had never been and everything since had. The server does not ask whose edit it is: who may edit may also overwrite.
- After 300 edits, 4 MiB of them, or 10 s of the engine's work on them, the saved file takes the place of the old one in `State`. An undo does not reach behind that, nor behind edits that took the engine more than 4 s together: it has to make them again.
- An edit with the `id` of one already in the log is refused with `nothing`: its author lost the connection before hearing of it, and sent it again.

| `Refused` | Meaning |
|---|---|
| `nothing` | it changes nothing |
| `gone` | somebody deleted its place |
| `changed` | undo: somebody has changed the same place since |
| `old` | too long ago |
| `impossible: …` | the reason, in English: a pivot table, a drawing, a table heading; a table, conditional formatting, sparklines, protected ranges or scenarios that rows or columns would leave in their old place (also those of another sheet that are about cells of this one); a part of an array formula; merged cells over a table; the last sheet that can be seen |

- The engine moves merged cells, filters, validation, links, comments, drawings, charts and names with rows and columns. It leaves page breaks, the remembered sort order, the selection in custom views and "ignore this error" marks where they were; no edit is refused for these.
- A `Cursor` of a workbook is JSON, `[sheet, first row, first column, last row, last column]`, all from 0. A page takes anything else as nobody's.

## A Word document
| Payload | Bytes |
|---|---|
| `State` | parts, each behind its length as a u32: the file the room was opened from, the shared state, and every edit since |
| `Edit`, `Changed` | an edit, as `yjs` update format 1 |
| `Join` state vector | any byte when the page has the file of this room; then the first part of `State` is empty |

- The page opens the file without its text and then loads the state and the edits, all with `@betteroffice/docx` in the version of `src/word/package.json`. Two versions may give one file other names for the same paragraphs.
- The file in `State` stays the same as long as the room lives: every save is made from it and the state.
- An edit that the server cannot merge closes the socket of its author with 1002, and the others connect again.
- Not every edit can be written into a Word file (`src/word/README.md`, "Known refusals"). The save after 5 quiet seconds, at most 60 s after the first edit, finds it: `SaveFailed` 4, until it is undone.

## Close codes
| Code | Meaning | Client |
|---|---|---|
| 1001 | server stops | connects again |
| 1011 | the server failed; what was confirmed is kept | connects again |
| 1002 | a message that is not in this contract, or an update that is not an edit of this text | reports it, does not connect again |
| 4401 | session ended | sign-in |
| 4404 | no such file, share ended, or a file in a vault | says so; unsent edits can be copied |
| 4408, 4429 | silence; the client does not read | connects again |
| 1009 | a message over the limit | as 4413; the web app does not send one |
| 4413 | the text would be too large, or the journal passed 32 MiB | says so, takes the unconfirmed edits back and offers the text that had them to copy |
| 4415 | cannot be opened here: not UTF-8 text, not a readable workbook or Word document, a Word document whose edits could not be saved, or above the limit when opened | offers the download |
| 4503 | the room or the server is full | says so |

## Saving
- After `Save`, after 5 s without an edit, at the latest 60 s after the first unsaved edit, and when the last person leaves. Nothing is stored when the content is equal to the saved one.
- As the person who edited last. When that person has lost the right meanwhile: as another person in the room who may edit, else as the owner.
- The text gets back the line endings and the byte order mark it had when it was opened.

## Restoring an earlier version
While anybody is in the room, a viewer included, or an edit is not saved yet, `LiveEditing::in_use` is true and a restore is refused with 409 `file_in_use` (ADR-026).

## The room and its id
- The room stays 10 minutes after the last person has left, so that a lost connection can come back with its edits. After a restart of the server it is rebuilt from the journal under the same id, and so it is 30 s after a room broke (a journal write failed), if nobody opened the file before.
- Opening a file that changed outside starts a new room when the old one has nobody in it and nothing unsaved.
- A client with unsent edits that gets another `room_id` in `Hello` does **not** send `Join` with its old state. It stores its text through the ordinary upload with its last revision as base, so ADR-005 keeps both, and then opens the new room.

## Rights
Checked before joining, again every 2 s while the socket is open, and by the tree at each save.
