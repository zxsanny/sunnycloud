# AZ-3974: how iOS Live Photos and edited photos are stored

## D40 (decided 2026-12-12: A): one server file per resource, or one combined file?

Needs attention: what `client_meta` revisions carry cannot be rewritten after users back up.

**A (recommended): one server file per PhotoKit resource, the phone's original bytes, linked by a group key.**

- Live Photo: `IMG_0001.HEIC` and `IMG_0001.MOV`. Edited photo: `IMG_0001.HEIC` and `IMG_0001 (edited).HEIC`, the
  Android naming (`backup/pipeline.rs:308-316`, `checkpoint/upload_name.rs:15-29`). Edited Live Photo: four files.
- Checkpoint: one row per resource; `group_id` = `PHAsset.localIdentifier`, `content_identifier` =
  `<localIdentifier>/<resource role>`; `asset_id` (an i64, `source.rs:46`) = 63 bits of a hash of
  `content_identifier`, so the host needs no new call.
- `client_meta` gains `group` and `role` (today `device`, `asset_id`, `original`).
- Reinstall: links by content hash as today (AZ-3998), 0 media bytes; needs no `client_meta`.
- Visible cost: until the web gallery pairs by `group`, a Live Photo shows as a photo and a short video.

**B: one combined file per Live Photo** (still with the video embedded). One entry in the gallery; but the server bytes
are no phone file, a download does not give the originals back, and a reinstall uploads nothing only if the file can be
rebuilt byte for byte.

Keeping only the still loses data and is not offered.

| | A: separate files | B: one combined file |
|---|---|---|
| Server files: photo / edited / Live / edited Live | 1 / 2 / 2 / 4 | 1 / 2 / 1 / 2 |
| Bytes on the first backup | the resources themselves | about the same, plus building the file |
| Media bytes after a reinstall | 0 | 0 only if the rebuild is byte for byte |

**Decided by the owner, 2026-12-12: A** ("Yes, separate files").

Second opinion (independent agent, Opus, without these options): A, same columns.

## Recorded in

18 section 4, IT-18-10, spec-gaps row IT-18-10, FT-P-33, gap-decisions row 21. For the shared crate (E-27): AZ-4019
adds the two columns, the descriptor fields and `group` / `role` in `client_meta`. For E-31: what FT-P-33 asserts is
written in `blackbox-tests.md`.
