# 22 Live edit

**Status**: text files (AZ-4766 to AZ-4768) and the opening and saving of Excel files (AZ-4771); editing them follows (AZ-4772). Word files open, merge and save (AZ-4775); their editor follows (AZ-4776).

## 1. Overview
**Purpose**: several people edit one file at once, and the server owns the file while they do (ADR-025).

**Single responsibility**: one room per open file, which merges edits, keeps them safe and saves the file.

**Upstream**: `contracts` ports of 02 (who may see and change a file, commits), 03 and 04 (file content), 01 (names); the database for the journal; `yrs` for merging. It imports no component crate. Office files are read and written by `office-runner`, over a socket (`contracts/22_live_edit/office_process.md`).

**Downstream**: 11 (the two `/live` sockets), 12 (composition).

## 2. Parts
| File | Does |
|---|---|
| `text.rs` | `SharedText`: the text as a `yrs` document with LF ends; reading and writing the file with its byte-order mark and CRLF; the size limit |
| `content.rs` | what a room holds, whatever the kind of the file: `Content`, and which kind a file name is |
| `office.rs` | an office file in the Office process: starting its engine, opening, saving, and the check of what was saved |
| `excel.rs` | an Excel workbook as the content of a room: a file and the log of edits since |
| `word.rs` | a Word document as the content of a room: the file, a state and the edits since, as bytes |
| `send.rs` | storing the saved bytes: at once up to 2 MiB, in blocks above |
| `wire.rs` | checks what a browser sent before `yrs` decodes it: only text and deletions, only on top of known edits. The library follows nested content down the stack without a limit, so one small update could end the process |
| `room.rs` | the room: one task that owns the text, the people in it, the journal writes and the saves |
| `journal_repo.rs` | the sealed journal in PostgreSQL (`live_edit_rooms`, `live_edit_updates`) |
| `store.rs` | rights, reading the file and saving a revision through the ports |
| `service.rs` | `LiveRooms`: finds or opens a room, and brings rooms with unsaved edits back at the start of the server and after a room broke |

## 3. Rules
- Only the room writes the file while it is open, always on the revision it last saved or read. A file changed outside becomes a conflict copy, as with any upload (ADR-005).
- An edit is confirmed only after it is in the journal, so a hard stop loses nothing that was confirmed.
- A save waits for 5 quiet seconds, at most 60 s after the first unsaved edit, and comes at once on request and when the last person leaves. It is an ordinary revision by the person who edited last.
- A failed save is told to everyone and tried again every 30 s; the edits stay in the journal.
- Rights are read again every 2 s and at each save (AC-96).
- A room has an id. A browser's copy from another room is never merged, because all its text would appear twice.
- A room stays 10 minutes after the last person has left, so a lost connection can come back.
- With 64 rooms open, the one that has been empty and saved the longest ends for a new one.
- A file in the trash keeps its journal, and the save is tried again until it is restored or deleted for good.
- An office file is never parsed in the API process. Its engine is a process of its own: when that crashes, hangs or takes too much memory, this room ends, is rebuilt from the journal, and no other room notices. A room that breaks again and again waits ever longer.
- The edits of a workbook are one log in the server's order, made on the same file with the same code (`src/excel`) by the engine and by every page. An edit is read anew after those its author had not seen, tried and written once before it is confirmed, and refused with a reason otherwise (`contracts/11_http_api/live_edit.md`, "A workbook").
- A saved office file is compared with the one it came from before it is stored. When a part that nobody touched is gone or damaged, nothing is stored, the last good revision stays and the people are told; the save is tried again after the next edit or `Save`.
- Vault files are never opened here: the server cannot read them.

## 4. Limits
Text file 2 MiB, office file 10 MiB (256 MiB unpacked, 768 MiB of memory for its engine, 1.5 GiB for a Word one), 20 people in a room, 64 rooms in the process, 8 sockets of one account. A journal over 16 MiB is written anew from the merged text, and one over 32 MiB takes no more edits.

## 5. Data owned
`live_edit_rooms` and `live_edit_updates`, both under row-level security by owner and sealed like other content. A room's rows go when it closes with everything saved.

## 6. Contract
`contracts/11_http_api/live_edit.md`.
