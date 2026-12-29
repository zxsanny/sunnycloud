---
title: No check runs the Word engine as the server does; a new Bun has to be tried there by hand
applies_when: updating Bun or @betteroffice/docx, or changing src/office/src/{engine,jail}.rs
source: loop 60, 2026-12-29
---

`bun test` in `src/word` runs without the jail, the memory limit and the seccomp profile, and CI only builds the image. A Bun that cannot
start in the `office` container would be noticed first by a person who opens a Word file.

By hand, without building an image: start a throwaway container of any local `sunnycloud-api` image with the options of `office` in
`deploy/compose.yml` (no network, read-only, all capabilities dropped, `seccomp/decoder.json`, 2 CPUs, 4 GB) and
`--entrypoint office-runner`. Mount the new `bun` (from `oven/bun:<version>-distroless`) over `/usr/local/bin/bun` and a `src/word/dist`
built with it over `/usr/local/lib/sunnycloud/word`, and a short folder under `/tmp` as `/run/office` (a socket path holds 108
characters). A client connects to `office.sock`, sends `word\n` and then OPEN, STATE, EDIT and SAVE (`src/word/src/frames.ts`).

Measured with 3, 2,000 and 12,000 lines: Bun 1.4.5 peaked at 247, 324 and 914 MB, Bun 1.5.0 at 230, 325 and 942 MB; the limit is 1,536.
