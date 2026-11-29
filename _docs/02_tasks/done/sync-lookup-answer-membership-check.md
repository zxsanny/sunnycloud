---
kind: queue-item
order: 500
source: found in batch 142 (AZ-3971 D11 second opinion)
origin: agent
severity: medium
depends_on: []
status: done
blocked_on:
created: 2026-11-28
scanned:
---
# The client refuses a lookup answer that names a hash it did not ask for

Status: done in batch 145 (AZ-3971, with D11): `checked_lookup` in `src/sync-core/src/tree_ops.rs`; a duplicate is a repeated `revision_id` (one hash may answer two live files); tests in `src/sync-core/tests/tree_lookup.rs` and the ST-13-3 lookup case in `src/sync-core/tests/malicious_server.rs`.

## Problem
`lookup_revisions` (`src/sync-core/src/tree_ops.rs:47-63`) appends every item the server returns without checking that
its `content_hash` was one of the hashes sent in that chunk. A buggy or hostile server could answer a hash the client
never asked for, or link a local asset to a revision that does not hold it, so a phone's reinstall rebuild would count
an asset as backed up when it is not (AZ-3998, AZ-3982). `src/sync-core/tests/malicious_server.rs` (ST-13-3) has no
lookup case, and the unit fake (`src/sync-core/tests/tree_lookup.rs:23-29`) answers by serialising the client's own
type, which is how the missing `size` (D11) stayed hidden.

## Outcome
An item whose `content_hash` is not in the chunk's request (or a duplicate item) makes the call fail with
`ProtocolViolation`; the unit fake answers the server's documented JSON literally.

## Code sections
`src/sync-core/src/tree_ops.rs`, `src/sync-core/tests/tree_lookup.rs`, `src/sync-core/tests/malicious_server.rs`.

## Acceptance checks
- A lookup answer with a foreign hash, and one with a duplicate, each give `ProtocolViolation`.
- The fake's answer is the literal server JSON of `api_v1_surface.md:122`.

## Needs
D11 answered first (the item shape).

## Constraints
none
