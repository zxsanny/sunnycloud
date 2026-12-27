# Batch Report

**Batch**: AZ-4931 to AZ-4934 (loop 46)
**Tasks**: AZ-4931_play_mts_videos, AZ-4932_drag_and_drop, AZ-4933_open_zip, AZ-4934_make_zip
**Date**: 2026-12-27

## Tests

- Web: 1,706 of 1,706 unit tests passed (full suite, under the power guard); type check and lint clean.
- In a real Chromium under the site's content security policy: opening and making a protected zip, dragging two files.
- Our zips read by 7-Zip 26 (`AES-256 Deflate`) and, without a password, by `unzip`; zips of 7-Zip and Info-ZIP read by us.
- Rust: every decoder test that needs no container, the units of the changed crates, clippy, format.
- The shipped ffmpeg 9.1 with the new arguments: interlaced 1080 clips with AC-3 and with LPCM sound become progressive H.264 with AAC.
- The migration, up and down, on PostgreSQL 18 with sample rows.
- **Not run here**: the container suite of the decoder and the database suite (CI runs them on `dev`), a clip of a real camcorder, Firefox and Safari.

## Code Review Verdict: PASS after fixes

The zip code had an independent reviewer: 2 high, 4 medium, 3 low findings, all fixed.

| finding | fix |
|---------|-----|
| Very many equal names hang the Worker | counting goes on from the last number |
| A flat zip with many files freezes the page | one pass over the entries |
| Unpacked files stay, or go while a row still offers Retry | `MadeFiles` counts who may still read them |
| Names the server refuses break "Extract all" | replaced with `_` |
| An absurd date fails the whole upload batch | the time of now instead |
| Empty password called "damaged"; wrong password accepted for an old zip with an empty file | asked again; a file with content is checked first |
| Late cancel leaves a file; a second click extracts twice | checked after the write; the dialog stays busy |
