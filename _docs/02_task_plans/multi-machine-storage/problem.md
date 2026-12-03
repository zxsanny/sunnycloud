# Research input: personal storage across the user's own devices

Standalone research input (2026-12-03). Output class: technical-component selection (architecture and protocols).

## The owner's words (verbatim, answer to "what should server on Windows and Mac mean?")

"I'm really not sure here. That's all depends on how would be easier and better for end users.

I want to store my files and my photos and my docs and secrets on my devices, secrets and docs should be replicated across
devices, photos, videos and files could be stored in 1 or 2 devices with large storage. Probably "Join one server" would
fit this requirement... Not sure.

Also, investigate what other possible solutions could be applied here, and what possible ways to do the requirements above
exists, and what would be the best way for the most of the people"

## Requirements so far

| # | Requirement |
|---|-------------|
| R1 | A folder the user marks keeps a copy on two machines; every other file keeps one copy in the pool |
| R2 | A daemon on Linux, Windows and macOS, with syncing (an alternative to Resilio Sync) |
| R3 | The installer asks what to use and how much space; in the terminal on Linux, in a GUI on Windows and macOS |
| R4 | The owner's machines: rig (shared Linux host with a public IP, runs the live site), zxstation (Linux, behind NAT, a 1.8 TB disk may join), a Mac, phones |
| R5 | The user's files, photos, documents and secrets are stored on the user's own devices |
| R6 | Secrets and documents are replicated across the user's devices |
| R7 | Photos, videos and files may be kept on only one or two devices with large storage |
| R8 | The way chosen must be easy and good for end users; the best way for most people |

## What exists today

A Rust server (Linux, Docker Compose) with PostgreSQL, its own HTTPS sync protocol (2 MiB blocks, BLAKE3, server order),
a Svelte web app, a partly built desktop daemon, planned Android and iOS apps, and a planned client-side encrypted vault
(v1.2). AGPL-3.0. Details: `_docs/00_problem/`, `_docs/02_document/architecture.md`, `decisions.md` in this folder.
