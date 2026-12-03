# Feature: storage pool across machines (draft, not yet decomposed)

Status 2026-12-03: owner decision taken (`decisions.md` D1: pool that adds space); requirements below still open. Size:
13 points or more (new subsystem, replaces part of ADR-002), so it goes to `/decompose --feature` once they are answered.

## Description (operator, verbatim)

"well, regarding sunnycloud at all - the system should allow to store on multiple machines and retrieve from the multiple
machines. Is it implemented? I have rig and zxstation. Use them as multi-machines setup"

Then, of the three offered meanings: "Pool that adds space" (files spread across machines so their disks add up).

## Requirements given 2026-12-03 (operator, verbatim)

"1. yes, folders you mark. So it would add redundancy. Btw if then would be possible to install server on the windows and
mac, with syncing capabilities, that would be perfect, alternative to resilio sync. The only thing is how exactly to
syncronise things, could use bittorrent protocol as well
2. use that disk. Btw installator should ask from user during the installation process what to use, and how much space
sunnydrive allow to use. It should be daemon on linux, windows and mac , and installation and asking in linux in
terminal, windows and mac - in GUI"

| # | Requirement |
|---|-------------|
| R1 | A folder the user marks keeps a copy on two machines; every other file keeps one copy in the pool |
| R2 | The software runs as a daemon on Linux, Windows and macOS, with syncing (an alternative to Resilio Sync) |
| R3 | The installer asks which disk or folder to use and how much space may be used; in the terminal on Linux, in a GUI on Windows and macOS |
| R4 | zxstation's 1.8 TB disk joins the pool. Nothing on it has been read or changed; erasing it still needs the owner's explicit word after its contents are shown |
| Open | What "server on Windows and Mac" covers, and the transfer protocol (BitTorrent named as a possibility) |

## Today

- One API process, one PostgreSQL, one local blob volume (ADR-002). No second storage place exists.
- Seam: the `BlobWriter` / `BlobReader` ports (`src/contracts/src/blobstore/writer.rs:11`, `reader.rs:11`). Component 04
  is the only owner of `blobs/`; `blob_path` is used by the writer, reader, GC sweeper, orphan sweeper, inventory, scrub
  report and registry (`src/components/04_blobstore/src/`).
- Blobs are encrypted by the API before they reach disk, so another machine can hold them without the master key.

## Measured 2026-12-03

| What | Value |
|------|-------|
| rig to zxstation, 100 MB over ssh (opened from zxstation) | 3.9 s, about 25 MB/s (connection set-up included) |
| zxstation to rig, 100 MB over ssh | 3.3 s, about 30 MB/s (connection set-up included) |
| round trip | 18.6 ms |
| direction | zxstation can open a connection to rig; rig to zxstation's LAN address is closed |
| rig `/azaion-media` | 1.4 TB free |
| zxstation `/develop` | 290 GB free, 84 % used, fills during builds |
| zxstation `/dev/sda` (1.8 TB WDC Red) | not mounted; partition types: Microsoft reserved + LDM data, a Windows dynamic disk, so it probably holds Windows data; contents not read |

AC-2 asks for 90 % of the link up to 1 Gbps. A file that lives on zxstation cannot be served faster than the link
between the two machines allows.

## To settle in the scenario walk (not yet decided)

- A machine is offline: reads of files that exist only there, new uploads, quota and free space.
- The database stays on rig: losing rig loses the index of every file, on both machines, without a database copy
  elsewhere (need N6).
- Account deletion within 15 min (AC-27) when the machine holding a file is offline.
- Scrub (AC-24), garbage collection, orphan sweep, backup and restore (AC-65) across machines.
- Trust between the machines and what the second one may see (ciphertext only, no master key).
- Install effort (AC-22) for an operator with one machine: the pool must stay optional.

## References

`decisions.md` (this folder); `_docs/02_document/adr/002_single-host-compose-with-one-api-process.md`;
`_docs/02_document/components/04_blobstore/description.md`.
