# Code Review Report

**Batch**: 143, AZ-4400 (`edited_since` current revision), AZ-4401 (supervisor wall margin), AZ-3866 (decoder perf, security, acceptance), AZ-4008 (passphrase policy) | **Date**: 2026-11-28 | **Verdict**: PASS_WITH_WARNINGS after one auto-fix round (no Critical or High; Medium and Low fixed, one Low moved to backlog, one not fixed with reason)

Two read-only agent passes (API and worker; decoder and vault), each finding checked here against the code.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Medium | Bug | `decoder/tests/container/st_logs.rs:103` | The gated ST-10-4 case forbade the bare job id, which AZ-4402 adds. | Fixed: only paths are forbidden (`/scratch`, the job and scratch host paths). |
| 2 | Medium | Spec-Gap | `decoder/tests/container/st_sniffing.rs:126-130` | ST-10-3 classified a job by its first tool. | Fixed: every logged call of a job must belong to one path; image-path inputs make no ffmpeg or ffprobe call. |
| 3 | Low | Bug | `worker/src/slot_loop/watchdog.rs:76,92` | `Instant + Duration` can panic on an absurd configured grace; the keys have no range. | Backlog `worker-timer-config-ranges`. |
| 4 | Low | Spec-Gap | `tests/consumer/suites/worker/test_it_09_11_watchdog.py:74-77` | The H2 decoder-wall case does not read the slot's readiness. | Not fixed: the interactive slot item is gated out of `/readyz` during a `run_file` case (`h2cases.py:146`); `slot_loop_watchdog.rs:157-162` asserts it. |
| 5 | Low | Maintainability | `test_it_09_11_watchdog.py:1-4` | Stale docstring. | Fixed. |
| 6 | Low | Style | `shared/error/tests/client_parse.rs`, `problem_body.rs`, `sync-core/tests/wire_table.rs` | New tests without Arrange/Act/Assert. | Fixed. |
| 7 | Low | Maintainability | `contracts/shared_error/sc_error.md:32`, `epics/E-02_cross-cutting-error-model.md:93` | The `ApiError` row predated `params: BusinessParams`. | Fixed. |
| 8 | Low | Spec-Gap | `st_arguments.rs:9,66`, 10 `tests.md:261` | The no-shell proof credited the parent check (`sh -c` execs its last command). | Fixed: reworded; a direct proof with logging stubs for `sh`, `dash`, `bash` in the test-stubs stage, with a control. |
| 9 | Low | Spec-Gap | `pt_idle.rs:195-224` | The lower bound of the `Alive` interval was not judged. | Fixed: at least 4.5 s judged. |
| 10 | Low | Maintainability | `scripts/ci/decoder-suite.sh:51-56` | The perf mode could print OK after running nothing. | Fixed: extra arguments refused; each prefix must match exactly one case. |
| 11 | Low | Spec-Gap | `vault-core/src/passphrase.rs:30,45` | The rejection threshold was not pinned by a boundary test. | Fixed: boundary draws and an independent threshold check; mutations at 2,528, 2,559 and 2,561 fail. |
| 12 | Low | Spec-Gap | `vault_core_api.md:22`, 19 `description.md:27` | "Characters" undefined. | Fixed: Unicode scalar values, input as given. |
| 13 | Low | Security | `passphrase.rs:21` (zxcvbn 3.1.1) | zxcvbn copies the passphrase and frees it without zeroizing. | Recorded: contract open point 10 and 19 §4. |
| 14 | Low | Maintainability | `st_sniffing.rs:85-99` | `env_of` duplicated. | Fixed: one `stub_log.rs`. |
| 15 | Low | Maintainability | `perf.rs`, `pt_transcode.rs` | Silent defaults without a reason. | Fixed: `expect`, or a one-line reason. |

## Checked and fine

- The OpenAPI change is one added optional property; the problem schema test matches body keys to the schema; `ApiError::parse` stays total; every other `BusinessParams` construction uses the default spread; the no-alloc invariant of tier-2 errors holds (the `Box` is the HTTP wrapper's one allocation per error response).
- Naming the current revision leaks nothing: the delete is account-scoped and the caller can read the node's current revision anyway; the hint-only rule is written where hosts read it.
- The worker's metrics count one timeout kill per call either way; readiness changes only on `Unhealthy`; no other test relied on the old trip time.
- The test stubs and their `reach` and `parent` behaviours exist only in the test-stubs stage; the release image stays stub-free.
- The word-index draw is unbiased (threshold 2,560 = 2^32 mod 7,776), uses only the injected `RandomSource`, returns `Rng` on a failing or stuck source, and zeroizes its buffers.
- No hand-written changed file is over 500 lines (the generated `schema.d.ts` is exempt).
