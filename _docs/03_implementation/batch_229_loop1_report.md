# Batch Report

**Batch**: 229
**Tasks**: AZ-3940_worker_large_upload, AZ-4005_argon2_s7_benchmark_spike; parked: AZ-3799, AZ-3951, AZ-3952, AZ-3932, AZ-3972, AZ-3836, AZ-3983, AZ-3984
**Date**: 2026-12-15
**Tracker**: AZ-3940 and AZ-4005 In Testing; the parked tasks stay To Do
**Last cumulative review**: batches 207-227

Two owner decisions of 2026-12-15 applied: D47 (park the tasks that only measure reference machines or build device test
harnesses) and D48 (vault memory limits).

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3940_worker_large_upload | Done, with speed, heap and Firefox/Safari checks waived (D47) | `src/web/src/lib/transfer/queue.svelte.ts`, `src/web/tests/ui/transfer.ui.spec.ts`, contract 16 `transfer_service.md` 1.2.1 | 1 new browser spec | a small leak found and fixed, below |
| AZ-4005_argon2_s7_benchmark_spike | Done (D48) | spike note, contracts 19 (`vault_format.md` 1.3.0, `vault_core_api.md` 1.4.0), 19 description and tests, E-29, spec gaps | none (decision record) | iPhone unlock time not proven, checked before v1.2 |

The acceptance table of AZ-3940 is in its spec (`done/`).

## The leak

The page kept the first file it ever sent for as long as the tab lived (its handle, not its bytes). `send(message)`
started the Worker and set its `onmessage` handler in the same function, so the handler kept `message` and its `File`.
The Worker now starts in a method of its own. The new browser spec fails on the old code and names the file.

## Code Review Verdict: PASS

One code change of 20 moved lines; no behaviour change besides the released handle. No finding.

## Test Suite

CI-parity: PASS on 2026-12-15: all steps of `src/web/ci/web-ci.sh` with the fix (1148 unit tests, 7 browser specs,
production build, licences, API drift, `bun audit`). No Rust file changed.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The vault header cannot be built as written: the recovery copy of the vault key is sealed over the whole header, which a new passphrase changes, but `rewrap_header` has no recovery key, and the recovery key must open every later header | `vault_format.md` (wrapped vault key, recovery); AZ-4010 AC-5 | owner decision before AZ-4009 | unclear |
| 2 | `file_id` is still undefined, and a conflict copy made by the server gets a new node id | `vault_format.md` open point 8; `tree_commit.md:36`; AC-60 | owner decision before AZ-4011 | unclear |
| 3 | The text form of the recovery key and the passphrase normalisation are not stated | `vault_format.md` open point 2; `vault_core_api.md` open points 2, 3 | owner decision before AZ-4010 | unclear |

Rows 1 to 3 change a stored format and are cryptography: each gets an independent check and its own question
(`design-decisions.md`).

## Commit

`[AZ-3940] [AZ-4005] Close large uploads, set vault memory limits`
