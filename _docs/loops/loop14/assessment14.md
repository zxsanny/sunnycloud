# Feature assessment — loop 14

loop: 14
feature: storage-machines-of-members
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-22
**Implement pass**: batches 290..292, completeness report `_docs/03_implementation/implementation_completeness_loop14_report.md`
**Verdict**: COMPLETE — 16 covered / 4 out-of-scope / 0 gap-clear / 0 gap-unclear

### Coverage matrix

S1 to S12 are covered; scenario, tests and state are one table in `_docs/02_document/tests/traceability-matrix.md` (§ Computers of
members). What came up while building:

| id | scenario | status | evidence | source |
|----|----------|--------|----------|--------|
| D1 | A computer joined again after a restore brings copies along | covered | `lent/erase.rs` (copies a computer brings along); `repo.rs` `ADOPT` | batch 291 |
| D2 | One account with many files is deleted | covered | `lent/erase.rs` (no mass deletion); `step_repo.rs` | batch 291 |
| D3 | A computer stops answering questions | covered | `lent/prove.rs`; `UNPROVE_EXPIRED` | batch 291 review |
| D4 | A computer vanishes in the middle of a repair | covered | `lent/repair.rs` (holds back no other); the part stays, security F2 | batch 292 |
| D5 | Two computers of one member | out-of-scope | `feature-description.md`: "Not walked: two computers of one member"; they count as one person, so a file goes to one of them | intake |
| D6 | Renaming a computer | out-of-scope | the same line | intake |
| D7 | A second main server after a takeover | out-of-scope | the same line | intake |
| D8 | The pool grows, files leave the main server | out-of-scope | `feature-description.md`: "No file leaves the main server and the pool does not grow"; AZ-4746, the next loop | owner 2026-12-22 |

### Gaps that need a decision (gap-unclear)

None.

### Gaps that are clear (gap-clear)

None.

### Not walked

- Lent computers on macOS or Windows: `feature-description.md` says Linux first.

### Harness gaps

None.
