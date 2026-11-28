---
kind: queue-item
order: 500
source: found in the cumulative review of batches 140-142 (finding 7)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-28
scanned:
---
# `import_hint` has one type in the sync client API

## Problem
The large-file request types `import_hint` as `bool` (`src/sync-core/src/upload/mod.rs:48`), the batch entry keeps
`Option<Value>` (`src/sync-core-proto/src/transfer.rs:54`), and batch 142 added a runtime refusal of non-boolean values
(`src/sync-core/src/small/wire.rs`, `small/run.rs`); `mobile_backup` passes it as JSON text (`src/mobile_backup/src/backup/pipeline.rs:320`, `:363`).

## Outcome
`BatchEntry.import_hint` is `Option<bool>` in `sync-core-proto`, the runtime check goes away, the Kotlin bindings are regenerated.

## Code sections
`src/sync-core-proto/src/transfer.rs`, `src/sync-core/src/small/`, `src/mobile_backup/src/backup/pipeline.rs`, the bindings, `_docs/02_document/contracts/13_sync_core/sync_core_proto.md`.

## Acceptance checks
A non-boolean hint cannot be built; the batch tests and the mobile bindings check pass.

## Needs
an owner answer: a shared contract type changes (needs attention under `design-decisions.md`).

## Constraints
none
