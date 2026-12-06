# Review, batch 168, loop 1: AZ-4515 repair in both directions

**Verdict**: PASS (one stale doc fixed; three points moved to later specs)

| finding | severity | outcome |
|---------|----------|---------|
| `system-flows.md` still said automatic repair is not part of v1.0 (scrub flow, open question 9) | nit (Docs) | fixed: repair from a data server's copy is AZ-4515; repair from a device copy stays open |
| Repair offers are serialized in the main server's process while the whole body is received, so one slow data server holds back every other offer | nit (Performance) | moved: spec note in AZ-4516 (a timeout on the offer route, or serialize per file) |
| A whole-file offer does not fit the proxy's body limit for a large file | important (Spec gap, routes) | moved: spec note in AZ-4516 (stream the body, or ranged offers) |
| The needs query reads `blobs` without an index on `unavailable_at` | nit (Performance) | moved: spec note in AZ-4520 (measure; a partial index belongs to 04) |

Checked and found sound:

- An offer is accepted only for a committed file marked unavailable and an enrolled data server; anything else is
  `NotEligible`. 04's `offer` checks the candidate against the main server's record and installs it only when it
  passes and the held file does not, clearing the mark; `KeptHeld` when the main file passes after all.
- One `blob_repaired` audit row with ids only (the blob, the data server). The migration swaps the event check
  additively; up, down and up again on a throwaway database.
- The data server offers only a copy that passes `check_held` against its replica's record; a key not held is never
  offered or treated as damage.
- The self-check walks held ids at most `limit` copies and `check_budget` bytes per step; a damaged copy is fetched
  again through the copy engine's own transfers, and 04 replaces it only with a passing candidate. Nothing is deleted
  when no holder can deliver; the copy is logged with ids and found again on the next pass.
- Files being uploaded or collected are neither needs nor offers nor self-check findings.
- A racy copy test (fetch order of two lanes) was made order-independent.

Public repository: added lines scanned for addresses and secrets before the commit.
