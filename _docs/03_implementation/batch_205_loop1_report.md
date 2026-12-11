# Batch Report

**Batch**: 205 (worktree session "desktop sync")
**Tasks**: AZ-3895_settings_app_shell, AZ-3896_account_screen, AZ-3897_folders_screen, AZ-3898_rules_screen, AZ-3899_settings_screen, AZ-3900_status_attention_screens
**Date**: 2026-12-11
**Last cumulative review**: batches 201 to 203

One commit: the six screens share one model and one window, and no part builds without the others.

## Task Results

| Task | Status | AC |
|------|--------|----|
| AZ-3895 | Done | AC-3 to AC-6 pass; AC-2 passes on Linux without the screen part; AC-1 and AC-7 NOT-RUN |
| AZ-3896 | Done | AC-1 to AC-5, AC-7 pass; AC-6 by search, tree NOT-RUN |
| AZ-3897 | Done | AC-1, AC-2, AC-4 to AC-6 pass; AC-3 NOT-RUN (dialog on a screen, AZ-3909) |
| AZ-3898 | Done | AC-1 to AC-5 pass; tree NOT-RUN |
| AZ-3899 | Done | AC-1 to AC-6 pass |
| AZ-3900 | Done | AC-1, AC-2, AC-4, AC-5 pass; AC-3 by search, tree NOT-RUN; AC-6 passes on Linux, Windows NOT-RUN |

The evidence per AC is in each spec under "As built". NOT-RUN has two reasons: this machine has no screen, and the Windows laptop is locked (operator need N11).

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_205_loop1_review.md](reviews/batch_205_loop1_review.md)

## Test Suite

- `sunnycloud-settings`, its test kit and `ipc_schema`: 123 passed, 0 failed, 1 skipped (needs a screen).
- fmt and clippy `-D warnings`, also for the Windows target (type check only): clean. `cargo deny`, `cargo audit` and the layering rules: pass.
- Line coverage: `model/` 75 to 100 % per file, `text.rs` 98 %; `app/` is not covered by unit tests.
- CI-parity on the whole workspace: deferred, at the latest before DONE.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The path of a pair's server folder is in no answer | AZ-3897 | Owner: a field in `PairView` | unclear |
| 2 | "Pause all" has no method | AZ-3899 | Owner: a method, or leave it out | unclear |
| 3 | The account has no name | AZ-3896 | Owner: a field in `AccountView` | unclear |
| 4 | The default excludes are in no answer | AZ-3898 | Owner: a method, or leave the line out | unclear |

## Next Batch: AZ-3669, AZ-3670
