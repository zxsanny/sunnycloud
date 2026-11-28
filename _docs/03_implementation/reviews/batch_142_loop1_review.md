# Code Review Report

**Batch**: 142, AZ-3865 (decoder suite H3), AZ-3971 (sync core against the real server), AZ-4007 (vault-core skeleton), AZ-4006 (envelope spike) | **Date**: 2026-11-28 | **Verdict**: PASS_WITH_WARNINGS after one auto-fix round (one High and the Medium and Low findings fixed; none escalated)

Two read-only agent passes on the specs and the diff (sync core; decoder and vault), each finding checked here against
the code; one parent finding from the decoder measurements. Design decisions of this batch, each after an independent
second opinion: D9 (vault envelope JSON form, open), D10 (PNG metadata bomb, open), D11 (lookup `size`, open), D12
(`edited_since` carries the current revision, applied as safe to accept unread: remediation task AZ-4400). Cards:
`_docs/03_implementation/spikes/AZ-4006_envelope_client_meta.md`, `_docs/02_task_plans/az-3865-decoder-h3/decisions.md`,
`_docs/02_task_plans/az-3971-sync-real-server/decisions.md`.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | High | Spec-Gap | `decoder/tests/container/it_corpus.rs:139-144` | IT-10-20 accepted any `DecodeError`, not only the listed `Unsupported`, `Corrupt`, `LimitExceeded`. | Fixed: only the listed codes; the sparse video's transcode asserts exactly `EncoderFailed{..}`, settled by the spec (`components/10_decoder/description.md:30`, `failure.rs:77-79`; 09 `description.md:73` reruns it once on CPU) and written into IT-10-20's expected result. |
| 2 | Medium | Bug | `decoder/src/exec.rs`, `handler.rs`, `video.rs` | The wall limit applied to each child, not to the job: a photo runs three children, so a hostile photo held a slot for 218 s against a 120 s `photo_job_timeout` (parent finding from the G-10-8 measurement). | Fixed: `Exec` keeps the job start and each child gets the time left; a spent wall answers `LimitExceeded{wall}`. Proving test `tests/image_hostile.rs::three_children_that_each_fit_the_wall_cannot_add_up_past_it` (fails on the old code with an `ImageResult` after 2.7 s against a 1 s wall) and two unit tests; on the container the 99-chunk photo now ends at 120.01 s. |
| 3 | Medium | Bug | `sync-core/src/small/wire.rs:55-57` | `import_hint` went to the wire as any JSON value; the server reads only a boolean, so a non-boolean failed the whole batch. | Fixed (sync round). |
| 4 | Medium | Spec-Gap | `sync-core/tests/real_stack/sweep.rs:384-396` | The refresh-sentinel check could pass with nothing sent. | Fixed (sync round). |
| 5 | Medium | Spec-Gap | `sync-core/tests/stack_support/case.rs:42-53` | The DEBUG log missed the `log`-crate records of reqwest and rustls. | Fixed (sync round). |
| 6 | Medium | Spec-Gap | `sweep.rs`, `case.rs`, `tests/tools/sync-core-suite.sh` | The whole-run token scan had holes (other cases' `.out` and proxy logs, failed cases, order). | Fixed (sync round). |
| 7 | Medium | Spec-Gap | `real_stack/batch.rs:241-250` | "clear_batch after results" passed with no `clear_batch` call. | Fixed (sync round). |
| 8 | Medium | Spec-Gap | `real_stack/recovery.rs:275-294` | The head-before-listing order came from the test's own calls. | Fixed (sync round). |
| 9 | Medium | Spec-Gap | `recovery.rs:108-188` | IT-13-16 case C had no leg and no NOT-RUN row. | Fixed (sync round). |
| 10 | Medium | Spec-Gap | `decoder/tests/container/it_transcode.rs:294-308` | IT-10-13a's bound came only from the runner's own log. | Fixed: measured on the harness side too (2.96 s; log 3002 ms). |
| 11 | Medium | Spec-Gap | `it_transcode.rs:409-419` | IT-10-19(b) waited 10 s where the spec says 2 s. | Fixed: ffmpeg gone and `work/` removed within 2 s; CPU idle read from cgroup `cpu.stat` (0.23 s). |
| 12 | Medium | Spec-Gap | `it_corpus.rs:116-135` | IT-10-20 never checked that a hostile-class answer restarts the runner. | Fixed: every answer asserts restart exactly when hostile-class; controls never restart. |
| 13 | Medium | Spec-Gap | `vault-core/tests/crate_graph.rs:253-273`, `vault_core_api.md:65` | The no-std check and the contract left out that `wasm` pulls std (`wasm-bindgen` default features). | Fixed: the contract and the test note name `wasm` among the features that pull std; the check covers the no-feature core natively and for wasm32. |
| 14 | Medium | Maintainability | `spikes/AZ-4006_envelope_client_meta.md` | The spike record still presented one form as the proposal after the second opinion. | Fixed: both D9 candidates with D9's labels, summary and AC-1 row rewritten. |
| 15-36 | Low | Spec-Gap, Maintainability, Style, Security, Bug | decoder suite and sync suite (22 items: probe exception wording, environment canaries, control after each refusal, `mknod` helper capabilities, `CgroupWatch` `Drop`, read-error handling, shared PNG helpers, docs and AAA comments; IT-13-3/5 reporting rule, upload count, non-empty stored response, doc comment, open point 29, path, dead code, `BLOCK`, raw body in panics, `LOG.set`, `2>/dev/null`, rerun rows, DS-09 for named cases) | Fixed (decoder and sync rounds). |

## Sync round

All sync findings fixed by the worker that built the suite: `import_hint` sent only as a boolean, any other value refused
with the existing `ProtocolViolation` before a record is saved or staged (2 new tests); the refresh sentinel must be seen
in a refresh request; the token scan also runs on FAIL, reads `<case>.out` and the proxy log, and ST-13-2 runs last and
fails when a case has no scan row; IT-13-7 asserts the clear and an empty store; IT-13-12 uses the shared resync helper
(tests.md says which part is product); IT-13-16 case C recorded out of this task's scope; one reporting rule for the
functional parts of IT-13-3 and IT-13-5; the Low items. Finding 5 (the `log`-crate records) in a second round: a small
`log::Log` adapter (`log` 0.4.35, already in the lock). Final real-stack run on the final binary: 9 PASS, 2 FAIL (the
open AZ-4400 and D11 legs), 3 legs NOT-RUN; the adapter check: IT-13-16 and ST-13-2 PASS, 0 sentinel hits.

## Checked and fine

- The batch-commit fix: the entry members equal the server's allow-list (`11_http_api/src/registry/transfer/wire.rs:93-126`); the strict fake refuses unknown members; `sync-core-wasm` and `mobile_backup` build.
- Every real-server leg goes to Caddy at `https://sunnycloud.test`; the scripted fake appears only in `malicious_server.rs`; NOT-RUN legs are rows plus the leftover, never PASS.
- The fault proxy listens on `127.0.0.1:0`, trusts only the stack's root CA over TLS 1.3, logs tokens as labels; the driver touches only its own labelled containers and the `sunnycloud-e2e` networks; output stays under the gitignored `e2e-results/`.
- The decoder gate filter drops exactly the one `known_failure_` and the eight `measure_` cases; every `it_10_*`, `ac_*`, `s5_*` case stays in.
- No multi-GiB buffers: DS-09 is generated in 64 MiB rounds, the 20 GiB video is a hole, the zlib bombs stream.
- The vault checks can fail: seeded failing cases for contract-constant drift, the std-feature parser, sunnycloud crates and pin drift; the Swift leg prints only `NOT-RUN(H-MAC)`.
- No changed file is over 500 lines.
