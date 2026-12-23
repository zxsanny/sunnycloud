# Contract: the Office process

**Component**: `office-runner` (`src/office`), messages in `src/office-shared`
**Consumers**: 22_live_edit
**Version**: 0.2.0
**Decision**: ADR-025, on the model of ADR-009

What reads an office file runs here and nowhere else in the server. The process has no network, no secret, no database and no folder of files; it gets bytes over a Unix socket and answers with bytes. It keeps nothing that a restart needs: a room's journal is in the API.

## One connection is one engine
- The server connects to `office_socket` (mode 0660, group `office_gid`) and sends one line, the name of the engine: `excel`, `word`, `check`. An unknown name closes the connection.
- The supervisor starts one process for the connection. It ends with the connection, and the connection ends with it. At most 100 at a time.
- What an engine leaves running is ended with it, and an engine cannot ask for another one: a connection from inside the process is refused.
- Before it listens the process tries one engine. Where the kernel cannot shut one off, it stops with the reason.
- Engines share nothing: what ends one ends one open file.

## Messages
Length u32 little-endian (of kind and bytes), kind u8, bytes. At most 64 MiB. One question, one answer, in turn.

| Question | Kind | Bytes | Answer |
|---|---|---|---|
| Open, first and once | 1 | the file | nothing |
| Save | 2 | - | the file as it is now |
| Compare, to `check` only | 1 | u32 length + the names of the sheets people took out, one a line (empty for other kinds); u32 length + the original; the saved file | nothing, or a refusal that names the part |
| An engine's own | 16 and up | | |
| `excel`: propose | 16 | u64 how many edits its author had seen, then the edit (`live_edit.md`, "A workbook") | the edit as it goes into the log; refused with the reason of `Refused` there |
| `excel`: follow, asked once and before any edit | 17 | u64 how many edits of the log the opened file has in it, f64 the time in its formulas, then those after them, each behind its length as a u32 | nothing |
| `excel`: removed | 18 | - | the names, in the opened file, of the sheets taken out since, one a line |
| `excel`: renew | 19 | the file it has just saved | nothing; it goes on from that file, and an undo does not reach behind it |
| `word`: state | 16 | - | the shared state as it is now, a `yjs` update. The first time the engine tries whether an edit of this file can be saved, and refuses the file when not |
| `word`: follow, in place of the first state | 17 | a state and the edits since, each behind its length as a u32 | nothing |
| `word`: edit | 18 | an edit of a person, a `yjs` update | nothing. One that is no edit of this document ends the engine, for the library may have taken in half of it |

| Answer | Kind | Bytes |
|---|---|---|
| Done | 0 | as above |
| Refused; nothing changed | 1 | why, as text |
| Unreadable: no file of this kind, or above a limit | 2 | why, as text |

## The check before a save
`check` opens both files as packages of parts and refuses the saved one when a part of the original is missing, or is there but damaged while it was whole. A missing part is right when it is `xl/calcChain.xml`, which Excel makes anew, or when nothing in the original refers to it but the sheets that people took out. It is a process of its own, so the engine that wrote the file does not judge it.

## Limits
| What | Value |
|---|---|
| Unpacked file | 256 MiB |
| Memory of an engine | 768 MiB resident, `word` 1.5 GiB, looked at every 100 ms; built-in engines also have it as their data limit, and start no other process |
| Time (the server's side) | opening 30 s, saving 60 s, checking 30 s; after that the connection is dropped and the engine killed |

## What an engine may do
Landlock lets it read only the paths its row names, write nothing and open no TCP connection. The container (or the systemd unit) has no network at all, a read-only root and no capabilities. An engine is the first process the kernel kills when memory runs out, and cannot be read by another one.

## Adding an engine
One row in `kind_of` (`src/office/src/engine.rs`): `BuiltIn` for a Rust engine in this binary, `Program` for another program (a Bun one, for example) with its command, its environment, its memory and the paths it may read, which for Bun include `/proc/self`. The program speaks the messages above on stdin and stdout.

`word` is `src/word`, run by Bun: `/usr/local/bin/bun` and `/usr/local/lib/sunnycloud/word` in the image. The server never decodes a Word document or an edit of one; it keeps the bytes and passes them on.
