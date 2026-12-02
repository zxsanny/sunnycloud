# The folder store's removal memory is one structure

**Task**: AZ-4434_folder_store_removal_one_structure
**Name**: The folder store's removal memory is one structure
**Description**: The folder store's removal memory is one structure
**Complexity**: 1 points
**Dependencies**: AZ-4418
**Component**: web folder store
**Tracker**: AZ-4434
**Epic**: AZ-3632 (E-26)
**Ref**: backlog `folder-store-removal-memory-one-structure`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `folder-store-removal-memory-one-structure`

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
