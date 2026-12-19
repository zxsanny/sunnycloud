# Feature assessment — loop 4

loop: 4
feature: waiting-requests-per-person
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-18
**Implement pass**: batch 01, report `_docs/03_implementation/batch_01_loop4_report.md`
**Verdict**: COMPLETE — 9 covered / 3 out-of-scope / 0 gap-clear / 0 gap-unclear

### Coverage matrix

| id | scenario | status | evidence | source |
|----|----------|--------|----------|--------|
| S1 | A person's write beyond 16 is refused 503 `overloaded`, `Retry-After: 1`, before body or handler | covered | AC-1; `tests/it/write_cap.rs` (status, code, header, handler count); `write_cap.rs::admit`, guard mounted after auth in `registry/mount.rs` | spec |
| S2 | Another person at the same moment is not refused | covered | AC-2; `tests/it/write_cap.rs` (admin passes at the member's cap); `account_cap.rs` per-account map | spec |
| S3 | A freed place (answer, error, client gone, panic) admits the repeat | covered | AC-3; `tests/it/write_cap.rs` retry; `account_cap.rs` unit tests; permit is dropped with the request future | spec |
| S4 | Reads, block and staged uploads, share links, workers, data servers are not counted | covered | AC-4; `write_cap::tests::reads_uploads_already_capped_and_callers_without_a_person_are_not_counted`; `write_cap.rs::counts` | spec |
| S5 | OpenAPI lists `overloaded` only on counted operations | covered | AC-5; `write_cap::tests::only_counted_operations_document_the_overloaded_answer`; `registry/document.rs` | spec |
| S6 | Normal clients (3 computers, web tab, phone) stay under 16 | covered | AC-6; code reading in the batch report (desktop `feed_loop/mod.rs:226`, web `transfer/jobs.ts:124-130`, phone backup sequential) | spec |
| S7 | Config key: default 16, range 1–1000, 0 refused | covered | AC-1 unit row; `sc_config` table range (generic range check, `shared/config/tests/ranges.rs`); `HttpConfig::check` | spec |
| S8 | A test that sends many writes of one person at once (feed ordering) | covered | AC-1; `datapath/ordering.rs` runs with a cap of 50, the test is about order | batch_01 discoveries #1 |
| S9 | Web app: a refused interactive write shows the generic 503 notice | covered | AC-6: not reachable in normal use under 16; behaviour unchanged | batch_01 discoveries #3 |
| S10 | Phone apps' reaction to a 503 on a write | covered | AC-6: the backup sends one request at a time, so it stays under the cap | batch_01 discoveries #4, spec flagged concern |
| S11 | Desktop retries after its own backoff, not `Retry-After` | out-of-scope | spec `### Excluded`: "Desktop sync retrying after the server's `Retry-After` … follow-up, queue item at loop close" | batch_01 discoveries #2, review |
| S12 | One bound over several people together | out-of-scope | spec `### Excluded`: "A bound over several people together: each person is bounded, the pool is not partitioned" | spec |
| S13 | The cap set at or above `db_pool_max` protects nothing | out-of-scope | review nit, documented in the key comment and `01_helper_config.md`; no start check by design (WR-1) | review |

### Gaps that need a decision (gap-unclear)

None.

### Gaps that are clear (gap-clear)

None.

### Not walked

- none

### Harness gaps

- `scenarios.md` absent for this feature (the item came from the queue with `problem.md` only); rows taken from the spec ACs, `### Excluded` and the batch report.
