# Sync client: `BatchEntry.import_hint` becomes `Option<bool>`

**Task**: AZ-4570_import_hint_option_bool
**Name**: Sync client: BatchEntry.import_hint becomes Option<bool>
**Description**: One type for `import_hint` in the sync client, per owner decision D21
**Complexity**: 2 points
**Dependencies**: none
**Component**: 13_sync_core (sync-core-proto, sync-core; bindings)
**Tracker**: AZ-4570
**Epic**: AZ-3650
**Ref**: backlog `sync-import-hint-proto-type`, decision D21 (option A)

## Acceptance checks
- AC-1: `BatchEntry.import_hint` is `Option<bool>` in `src/sync-core-proto/src/transfer.rs`; a non-boolean hint cannot be built.
- AC-2: the batch body sends `import_hint` only for `Some(b)` (as the boolean) and leaves it out for `None`; the runtime refusal in `src/sync-core/src/small/wire.rs` and its call in `small/run.rs` are gone.
- AC-3: a saved batch entry whose JSON holds `"import_hint":null`, `true`, `false` or no member at all still loads (mobile_backup and desktop checkpoint stores).
- AC-4: the committed Kotlin bindings are regenerated and `scripts/ci/mobile-check-bindings.sh` passes.
- AC-5: `sync_core_proto.md` records the retype as a major version with a change-log line; `uniffi_surface.md` keeps the `JsonValue` converter for `client_meta` only; `api_v1_surface.md` no longer describes the client's runtime check.

## From backlog `sync-import-hint-proto-type`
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

## Decisions

### D21 (2026-12-07, needs attention: a shared contract type changes)
Question: the small-file batch entry's `import_hint` is `Option<Value>` (`src/sync-core-proto/src/transfer.rs:54`) with a
runtime refusal of non-booleans (`src/sync-core/src/small/wire.rs:39-48`, `small/run.rs:153-155`); the large-file request
already has `bool` (`src/sync-core/src/upload/mod.rs:48`). Retype it?
- A: `Option<bool>`; `None` = absent (false). Reversible: yes today (saved batch rows hold `null`, which reads as `None`;
  no mobile build shipped). If wrong: nothing (the server refuses non-booleans, `src/components/11_http_api/src/registry/transfer/wire.rs:31-32`).
  Standard serde/UniFFI optional. Removes the runtime check, its error path and one test. Manual: regenerate the
  Kotlin bindings (`scripts/ci/mobile-check-bindings.sh --update`, CI gate `.github/workflows/ci.yml:554`); contract
  `sync_core_proto.md` v3.0.0 (a retype is breaking, `:98`), `uniffi_surface.md:22`, `api_v1_surface.md:284`.
- B: plain `bool` with `#[serde(default)]`: rejected, saved batch rows with `"import_hint":null`
  (`src/mobile_backup/src/checkpoint/repo.rs:143,170`, `src/desktop/daemon/src/local_index/repo/checkpoints.rs:55`) would
  fail to load and a pending batch could not resume, unless a custom deserializer is added.
- C: keep `Option<Value>` and the runtime check.
Recommendation: A (priority: the simpler option, and the cheapest moment is before a mobile build ships, as for D11).
Second opinion (independent, Opus): agrees, A; it found the saved-`null` rows that rule out B, and that web never sees the
field (`src/web/src/lib/transfer/protocol.ts:5-10`). Correction found: `mobile_backup` passes Rust `false`/`None`, not JSON text.
Answer 2026-12-07: A, `Option<bool>` (operator, "Yes, Option<bool>").
