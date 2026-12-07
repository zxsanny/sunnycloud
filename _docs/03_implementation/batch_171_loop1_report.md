# Batch 171, loop 1: AZ-4564 stale staged blob files, AZ-4565 decoder config hygiene

**Batch**: 171
**Tasks**: AZ-4564_stale_staged_blob_files_swept, AZ-4565_decoder_config_and_policy_hygiene (parent, sequential)
**Date**: 2026-12-07
**Tracker**: AZ-4564, AZ-4565 → In Testing after the commit (read back 2026-12-07: both In Testing)
**Why this batch**: every other task in `todo/` waits for an owner need (N5 Windows host, N7 disk, N8 zxstation
isolation, N9 check-in service) or a device (Mac, iPhone, phones); these two low backlog items needed nothing and were
taken in as tasks (intake commit `daf8509`).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4564 | Done | blobstore: 3 scan unit tests (staging names parsed, other spellings foreign, path rebuilt) and 4 integration tests (`orphan_sweeper/stages.rs`: off/report/delete, a stage beside a blob with a row, look-alike names kept, a stage written to after the scan kept); 36 tests in the target | review F1 (Low) |
| AZ-4565 | Done | `sc_config` 72, decoder lib, worker lib and `config` test (`nvenc` refused by the table), decoder `nvenc_probe` | review F2 (Low): AC-3 log line has no automated check |

## What was built

- AZ-4564: the orphan sweeper recognises `<id>.stage-<16 hex>` in the blob's own prefix folder. One older than
  `orphan_sweep_age` (48 h by default) is reported in `report` mode and, in `delete` mode, removed after its age is read
  again; `OrphanStats` gained `stale_stages`. AZ-4521 (data-server wiring) carries a note to run the same sweep on a
  data server's volume (AC-4).
- AZ-4565: `nvenc` is `one_of(&["on", "off"])` in the shared config table; the decoder's and worker's own checks and
  `WorkerError::Nvenc` are gone. The NVENC start-up probe runs one test encode per version of the decoder's params
  table (each under its own deadline) instead of reading the policy's current version; 10's layout entry says what the
  decoder may take from `policy`. A job whose wall is spent before its next child logs one line
  (`media tool not started: the job's wall is spent`).

## AC coverage

- AZ-4564 AC-1 to AC-3: `scan.rs` unit tests and `tests/orphan_sweeper/stages.rs`. AC-4: note in the AZ-4521 spec.
- AZ-4565 AC-1: `decoder/src/config.rs` nvenc test, `worker/tests/config.rs`. AC-2: `nvenc_probe` tests (off path on
  this host; the on path needs a GPU, as before). AC-3: skipped with reason: the refusal is a timing race no black-box
  test can force and the crate has no log capture seam (review F2).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | 10's layout entry said "never `policy`" while the decoder takes its plan and probe types from `policy` in many files | AZ-4565 AC-2 | entry reworded: types yes, decisions and current version no; AC-2 reworded to match | clear |
| 2 | A staged file being verified (read, not written) keeps its old write time; with a 1-minute sweep age a long verification could lose its staging file (offer retried, nothing lost) | AZ-4564 AC-2 | recorded (review F1); production default 48 h | clear |
| 3 | The data-server role has no process wiring yet, so its volume has no sweeper | AZ-4564 AC-4 | note in AZ-4521 | clear |

Backlog items not taken: `sync-import-hint-proto-type` needs an owner answer (a shared contract type changes);
`apps-show-third-party-attributions` is due before the vault (v1.2) ships; the test-harness items
(`decoder-suite-*`, `one-playwright-project`, `e2e-hostile-class-*`, `load-sensitive-*`, `test-suites-open-decision-convention`)
are infrastructure-test work the owner does not want now (2026-12-02); `release-compose-open-decisions` waits for
owner decisions; the two data-server items wait for AZ-4520 / AZ-4521.

## CI parity

CI-parity: PASS, 2026-12-07:
- `rust-lint.sh` and the five quick checks (`check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`,
  `check-audit-sql`): OK (psql through the `docker exec` wrappers of gotcha `ci-parity-tools-are-not-on-the-default-path`)
- `check-coverage.sh`: 3,933 of 3,939 passed at host load 80 to 98; the 6 failures are timing and concurrency tests of
  crates this batch does not touch (`sync-feed` hold_exhaustion, feed security_scoping and read_concurrency, `admin`
  purger drain and resume, `tree` 30-level move). All 6 passed when re-run alone. The gate applied to this run's data
  (`cargo llvm-cov report`, `COVERAGE_SUMMARY_JSON`): overall 90.37 %, every critical path at or above its minimum.
- vault and test-clock legs of `sunnycloud-server`, `test_hold` of `sunnycloud-http-api`: OK
- `decoder-suite.sh` on `sunnycloud-decoder:b171` built from this tree: 39 of 40 passed; the failure is
  `s5_progress_arrives_at_least_once_a_second…` (longest gap 1.049 s against 1 s), one of the host-speed cases of
  backlog `decoder-suite-host-speed-cases`. A second run of the suite at host load 13 to 35: 40 of 40 passed.

## Code Review Verdict

PASS_WITH_WARNINGS: `reviews/batch_171_loop1_review.md`.

## Next Batch

None buildable: the rest of `todo/` waits for N5, N7, N8, N9 or devices (`_docs/OPERATOR_TODO.md`).
