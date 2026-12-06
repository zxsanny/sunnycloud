# Contract: stored-form

**Component**: 04_blobstore
**Producer task**: AZ-4512 (stored-form file operations); port declared by AZ-4510
**Consumer tasks**: AZ-4513 copy engine (data server), AZ-4515 repair (both roles), AZ-4516 data server routes (main server hands out stored bytes)
**Version**: 1.0.0
**Status**: draft (frozen when AZ-4512 is accepted)
**Last Updated**: 2026-12-05

## Purpose

`StoredBlobs` handles one file in its stored (encrypted) form, so a copy on another server is byte for byte what the main server stores (ADR-019, requirement E1 for files). It is the only way a stored file leaves or enters a server outside the upload path. Signatures: `contracts::StoredBlobs`, `StoredCheck`, `OfferOutcome`; errors are `BlobError`.

## Shape

| Name | Input -> Output | Errors | Blocking? |
|------|-----------------|--------|-----------|
| `stored_len` | `blob_id` -> `u64` | `BlobMissing`, `Io` | async |
| `open_stored` | `blob_id, range: Option<ByteRange>` -> `ByteStream` of stored bytes | `BlobMissing`, `RangeNotSatisfiable`, `Io` | async |
| `check_held` | `&BlobRef` -> `StoredCheck` (`Passed`, `Failed`, `KeyNotHeld`) | `BlobMissing`, `Io` | async |
| `offer` | `&BlobRef, stored_len, body: ByteStream` -> `OfferOutcome` (`Installed`, `KeptHeld`, `Rejected`, `KeyNotHeld`) | `NoSpace`, `FreeSpaceFloor`, `Io`, `SizeMismatch` | async |

## Invariants

- `open_stored` returns the stored bytes unchanged; nothing is decrypted, on disk or in memory beyond the stream's chunks. A range past the end is `RangeNotSatisfiable`.
- A check runs the same chunk authentication as a normal read (every chunk, the last-chunk mark, the length). Only `Failed` is damage.
- A record whose master key id the local ring does not hold gives `KeyNotHeld`: no verdict, never damage (AC-80), nothing installed as counted, nothing held removed. The same check passes once the key arrives.
- `offer` stages the candidate, checks it, and installs it atomically and durably only if it passes and no held copy passes; a held copy that passes is never overwritten (`KeptHeld`). A cut offer leaves nothing that counts as present.
- On the main server an `Installed` offer clears the file's unavailable mark.
- Files being uploaded or collected are refused by the callers (21's routes and engine), which own that eligibility; 04 does not read upload or collection state.
- The operations behave the same on the main server and on every data server, and do not depend on where a candidate came from.
- Errors and logs carry blob ids only.

## Non-Goals

- Deciding what to copy or repair, or from which holder (21). Transport, routes and byte-range headers (11). Key delivery (21, D11).
