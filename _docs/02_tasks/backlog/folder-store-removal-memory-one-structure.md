---
kind: queue-item
order: 500
source: cumulative review of batches 152-154 (C3)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-01
scanned:
---
# The folder store's removal memory is one structure

## Problem
src/web/src/lib/files/folder.svelte.ts keeps `removedAt`, `inFlight`, `untilSettled` and `deletedHere` consistent by hand. `deletedHere` has no cap and is cleared only on open, while `removedAt` is capped at 5,000. Two tests read the private map through a cast (folder.removed.test.ts:27, realtime.applyChange.test.ts:91).

## Outcome
A delete is a removal with a marker in `removedAt`; one cap; a test accessor instead of the cast.

## Code sections
src/web/src/lib/files/folder.svelte.ts, folder.removed.test.ts, src/web/src/app/realtime.applyChange.test.ts

## Acceptance checks
The folder store tests of batch 152 stay green; no state piece beyond `removedAt` and the in-flight counter.

## Needs
none

## Constraints
none
