# Code Review Report

**Batch**: 157 (AZ-4438, AZ-4439) | **Date**: 2026-12-02 | **Verdict**: PASS_WITH_WARNINGS (6 Low); F3 fixed, the rest accepted or recorded

Full mode, one read-only pass by an independent agent (no build or test run by it); findings checked by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| F1 | Low | Maintainability | `pipeline_large_upload*.rs` | `all_blocks`, `LANES`, `MIB` copied into three test crates | Accepted (each integration test file is its own crate; shared helper is optional) |
| F2 | Low | Spec-gap | `pipeline_large_upload_callers.rs:76-95` | Two source-text rows remain (`root/lists.rs`, `root/api.rs`) | Backlog `large-upload-callers-by-behaviour`; the AC (renaming a binding in `root/domain.rs` breaks nothing) is met |
| F3 | Low | Doc accuracy | `pipeline_large_upload_callers.rs:3-5` | The header overstated the quota-ledger coverage | Fixed: names the tests that assert the tree-side ledger |
| F4 | Low | Dead code | `worker/src/slot_loop/config.rs:82-86`, `decoder/src/config.rs:164` | The `u32` clamps for cpu are unreachable from loaded settings (cap 1024) | Kept: a hand-built `LoopConfig` can still reach them |
| F5 | Low | Behaviour change | `worker/tests/config.rs:276-302` | The worker now refuses a zero cpu, memory or output limit at start (exit 3); before only the decoder did | Noted in the batch report; no compose file, test stack or doc sets such a value |
| F6 | Low | Test redundancy | `decoder/src/config.rs:279-308` | The decoder's 3x6 zero-limit test repeats `ranges.rs` and the worker test | Accepted |

## Checked and fine

- No test deleted or weakened: all 11 old `pipeline_large_upload` tests and all 19 identity config tests exist with identical assertions; exactly one test added (the account guard at upload start).
- Each binding of the removed `domain.rs` row is covered by a behaviour test (quota reserve, feed stamp and notifier, tree commit, blob writer, commit effects, `guard: accounts` by the new test, shown failing with an always-allow guard in a scratch copy).
- The new start test: one refill-and-resend like the existing commit test, no open-ended loop.
- Ranges (cpu 1..1024, memory and output 1B..1TiB) exceed every default, compose value and test value; only the worker and the decoder read these keys.
- `require_nonzero` still guards the two job timeouts (a duration's floor binds in production only) and four other keys; the exception is documented in the helper doc, the 10 description and the code.
- Files within the size cap (largest 332 lines); `config_validate/mod.rs` follows `config_loader/mod.rs`.
