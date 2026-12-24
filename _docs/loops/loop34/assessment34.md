# Feature assessment — loop 34

loop: 34
feature: file-version-history
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-24
**Implement pass**: `_docs/03_implementation/batch_AZ-4792_loop34_report.md`
**Verdict**: COMPLETE — 9 covered / 5 out-of-scope / 0 gap-clear / 0 gap-unclear

Tests: T = `02_tree/tests/tree/versions.rs`, P = `server/tests/pipeline_live_edit.rs`, M = the access matrices of 11, U = web unit tests, W = smoke walk.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | Get back what a change replaced | covered | T, W |
| S2 | Look at an old version without changing the file | covered | download; P, W |
| S3 | Undo a restore | covered | the replaced content is a version itself; T, W |
| S4 | A restore that does not fit the storage limit | covered | T |
| S5 | Somebody has the file open | covered | P, U, W |
| S6 | A shared or team file, by an editor | covered | T, P, W |
| S7 | The same by a viewer | covered | T, M, W |
| S8 | Another account | covered | M |
| D1 | An open editor saves every few seconds and floods the list | covered | U; `foldVersions` |
| D2 | A file in a vault | out-of-scope | D76: nothing replaces one |
| D3 | Remove one version for good | out-of-scope | D74 |
| D4 | The phone and desktop apps | out-of-scope | they receive the restored content; the list is on the web |
| D5 | Who restored | out-of-scope | the list says who saved; ADR-026 |
| D6 | See an old version in the browser, compare two | out-of-scope | AZ-4794, "Not here" |
