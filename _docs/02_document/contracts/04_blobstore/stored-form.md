# Contract: stored-form

**Component**: 04_blobstore
**Producer task**: AZ-4512 (stored-form file operations); port declared by AZ-4510
**Consumer tasks**: AZ-4513 copy engine (data server), AZ-4514 removal keeper (data server), AZ-4515 repair (both roles), AZ-4516 data server routes (main server hands out stored bytes)
**Version**: 1.1.0 (AZ-4514: `held_ids`, `remove_held`)
**Status**: draft (frozen when AZ-4512 is accepted)
**Last Updated**: 2026-12-06

## Purpose

`StoredBlobs` handles one file in its stored (encrypted) form, so a copy on another server is byte for byte what the main server stores (ADR-019, requirement E1 for files). It is the only way a stored file leaves or enters a server outside the upload path. Signatures: `contracts::StoredBlobs`, `StoredCheck`, `OfferOutcome`, `VolumeUsage`; errors are `BlobError`.

## Shape

| Name | Input -> Output | Errors | Blocking? |
|------|-----------------|--------|-----------|
| `stored_len` | `blob_id` -> `u64` | `BlobMissing`, `Io` | async |
| `open_stored` | `blob_id, range: Option<ByteRange>` -> `ByteStream` of stored bytes | `BlobMissing`, `RangeNotSatisfiable`, `Io` | async |
| `check_held` | `&BlobRef` -> `StoredCheck` (`Passed`, `Failed`, `KeyNotHeld`) | `BlobMissing`, `Io`; `OutOfRange` (record size the format cannot hold), `KeyUnavailable` (a held key id whose wrapped key does not open: the record is wrong, not the file) | async |
| `offer` | `&BlobRef, stored_len, body: ByteStream` -> `OfferOutcome` (`Installed`, `KeptHeld`, `Rejected`, `KeyNotHeld`) | `NoSpace`, `FreeSpaceFloor`, `Io`, `SizeMismatch`; `OutOfRange`, `KeyUnavailable` as for `check_held` | async |
| `volume_usage` | -> `VolumeUsage { held_bytes, free_bytes }` | `Io` (the blob root or a folder below it cannot be read) | async (walks the volume on the blocking pool) |
| `held_ids` | `after: Option<Uuid>, limit` -> `Vec<Uuid>` (id order; fewer than `limit` is the end) | `Io` (the blob root or a folder below it cannot be read) | async (walks the volume on the blocking pool) |
| `remove_held` | `blob_id` -> `()` | `BlobMissing`, `Io` | async |

## Invariants

- `open_stored` returns the stored bytes unchanged; nothing is decrypted, on disk or in memory beyond the stream's chunks. A range past the end is `RangeNotSatisfiable`.
- A check runs the same chunk authentication as a normal read (every chunk, the last-chunk mark, the length). Only `Failed` is damage. An offer replaces a held file that fails its check, is absent, or cannot be read (an I/O error such as a bad sector) with a candidate that passes; a staged candidate is removed when the offer installs nothing, also when the offer is cancelled.
- A record whose master key id the local ring does not hold gives `KeyNotHeld`: no verdict, never damage (AC-80), nothing installed as counted, nothing held removed. The same check passes once the key arrives.
- `offer` stages the candidate, checks it, and installs it atomically and durably only if it passes and no held copy passes; a held copy that passes is never overwritten (`KeptHeld`). A cut offer leaves nothing that counts as present.
- On the main server an `Installed` offer clears the file's unavailable mark, and so does a `KeptHeld` one (the held
  file passed its full check, so a stale mark cannot keep a repair loop offering). Only a committed row's mark is
  cleared. If clearing fails after the install, the offer returns `Io`; the file is installed and durable, and the next
  offer returns `KeptHeld` and clears the mark. A data server writes nothing to its database (implementation:
  `FileStoredBlobs::with_unavailable_marks` is set on the main server only).
- The key id is looked up before any file is read: `KeyNotHeld` also for a held file that is damaged or missing.
- An offer whose `stored_len` is not the length the record's size gives is `Rejected` before the body is read; a body
  longer or shorter than `stored_len` is `SizeMismatch`. A failing body is `Io`. Nothing changes in either case.
- A candidate is staged beside the blob file as `<id>.stage-<16 hex digits>` (its own name per offer), synced, checked,
  then renamed over `<id>` and the folder synced before `Installed` is returned. A staged file left by a crash is never
  read as the blob; nothing removes it automatically (the orphan sweeper treats it as a foreign name).
- Files being uploaded or collected are refused by the callers (21's routes and engine), which own that eligibility; 04 does not read upload or collection state.
- The operations behave the same on the main server and on every data server, and do not depend on where a candidate came from.
- `volume_usage` (AZ-4513, the data server's space rules): `held_bytes` sums the lengths of the regular files under `blobs/<aa>/<bb>/` whose name is a blob id in its own prefix folder; staged candidates (`<id>.stage-*`), parked files (`<id>.gc`) and foreign names are left out, and an absent `blobs` folder holds 0. `free_bytes` is the bytes an unprivileged writer can still allocate (`statvfs` `f_bavail`), as the writer's floor check sees them. A failure anywhere in the walk is `Io`, never a partial sum; a file removed during the walk no longer counts.
- `held_ids` (AZ-4514): the ids of the files `volume_usage` counts (a blob id in its own prefix folder; no staged, parked or foreign name), after `after`, in id order (the lowercase hyphenated spelling sorts as the id), at most `limit`. An absent `blobs` folder holds none; an unreadable blob root or folder is `Io`, never a short page.
- `remove_held` (AZ-4514): removes the blob file and syncs its folder before returning; absent is `BlobMissing`. It is for a data server's own volume, where 21's removal keeper decides; the main server removes through its GC sweeper only.
- Errors and logs carry blob ids only.

## Non-Goals

- Deciding what to copy or repair, or from which holder (21). Transport, routes and byte-range headers (11). Key delivery (21, D11).
