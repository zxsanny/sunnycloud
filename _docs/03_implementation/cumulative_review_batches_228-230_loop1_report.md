# Cumulative Review: batches 228 to 230 (loop 1)

**Date**: 2026-12-15
**Range**: `0a6aef2..` the commit of batch 230 (web transfer browser specs, text editor of AZ-4635, transfer queue fix, vault header and passphrases)
**Verdict**: PASS_WITH_WARNINGS

Phases 6 and 7 of `/code-review`: what the batches do to each other and to the architecture. Each batch had its own review
(`batch_228`, `batch_229`, `batch_230`, `batch_AZ-4635`). The Rust fixes at the start of the range belong to the review of
batches 207-227.

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| C1 | Low | Style | `web/src/lib/files/textFile.ts`, two tests | The byte-order mark stood in the source as an invisible character | fixed: written as `﻿` |
| C2 | Low | Docs | `vault-core/src/header.rs` | A comment named a function that does not exist | fixed in batch 230 |

## Cross-batch checks

| Check | Result |
|---|---|
| Text editor (AZ-4635) and the queue fix (batch 229) in `transfer/queue.svelte.ts` | They fit: a Worker that did not start is dropped and the next save starts a new one, and the Worker's handlers no longer keep the first file |
| The same rule in two places | A save and a small upload share stage, batch, retry count and error texts; only the waiting differs. One NFC table in two crates on purpose: `sc_names` and `vault-core` use the same Unicode 18.0 data, and the vault crate links no sunnycloud crate |
| Layers | `scripts/ci/layering.py`: 19 of 19 rules hold, with two new exact versions (`blake2`, `icu_normalizer_data`) |
| ADR-007 (vault) | Agrees with the code after D49 to D52. Open: what a device remembers of a vault (D53) |
| Contracts | `vault_format.md` and `vault_core_api.md` 2.0.0 have no consumer yet |

## Carried forward

- D53, and the layout of encrypted names (AZ-4659), before the browser and phone exports of the vault (AZ-4013, AZ-4014).
- From batches 207-227: F11, F12, F16, F17 are still open there.
