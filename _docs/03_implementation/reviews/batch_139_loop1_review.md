# Code Review Report

**Batch**: 139, AZ-4392 (block upload, DS-25, supervisor usage, PT-09-1, PT-09-3) | **Date**: 2026-11-27 | **Verdict**: PASS_WITH_WARNINGS after one auto-fix round (one Critical bug and one High spec gap fixed with tests; the rest Medium/Low, fixed or accepted)

Evidence was gathered by a read-only agent that was given the code and the specs, not this session's reading; each
finding below was checked here against the code before its outcome. The same pass covered batches 137-139 together
(`cumulative_review_batches_137-139_loop1_report.md`).

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Critical | Bug | `tests/consumer/Dockerfile:15` | The consumer image copies an explicit list of modules; `blockkit.py` was not in it, and `jobkit` imports it, so every suite that loads `jobkit` (media, worker) would fail at collection on every profile. | Fixed: `blockkit.py` added to the `COPY`. The H2 run of this batch builds the image from it. Not an auto-fix category by the matrix (Critical); fixed at once because it is a one-word build-list omission in this batch's own change, with no other reading. |
| 2 | High | Spec-Gap | `test_pt_09_1_overhead.py`, `test_pt_09_3_streaming_memory.py` (and batch 138's `test_pt_09_2_scaling.py`) | AC-1 asks for the values "measured and recorded with the host line"; they were only printed, and `run.sh` runs pytest without `-s`, so a passing run kept none of them. | Fixed: `h2cases.record_measured` records them with the host line through pytest's `record_property`; the report plugin keeps every test's recorded properties in `metrics.json` `measurements` by test id. Proving test `test_reporter_keeps_what_a_test_measured_in_metrics_json_under_its_id` failed before the plugin change. |
| 3 | Medium | Bug | `test_pt_09_1_overhead.py` (and `test_pt_09_2_scaling.py` `run_phase`) | The wait for FD's first job request was not asserted: a stuck start would sit out the whole run budget (30 min) and fail with a misleading count. | Fixed: asserted, with the lane named. |
| 4 | Medium | Spec-Gap | `test_pt_09_3_streaming_memory.py` | Status only: a first attempt that failed (`Stalled`, a hash mismatch while streaming) and passed on retry would pass. | Fixed: `("succeeded", 1)` for both jobs, as PT-09-1 and PT-09-2. |
| 5 | Low | Bug | `test_pt_09_1_overhead.py` | With no rows the per-job arithmetic divided by zero before the count assertion. | Fixed: the count is asserted first; the rate uses the fixed job count. |
| 6 | Low | Spec-Gap | `test_pt_09_1_overhead.py` docstring | "FD time is exactly its two renders": FD also hashes the 3 MiB input before each of its three answers per job, and the job polling shares the host; both land in the supervisor's share. | Fixed: the docstring says the value errs high, never low. |
| 7 | Low | Maintainability | worker suite | Duplicated helpers: `GATED`/`RENDERING` in PT-09-1 and PT-09-2, PT-09-1's own gate without the 503 wait, `blockkit.MP4_HEAD` equal to `h2cases.MP4_FTYP`, two upload entry points. | Fixed: `h2cases.GATED`, `rendering()`, `gate_out_both_lanes` in PT-09-1, `MP4_FTYP = blockkit.MP4_HEAD`, PT-09-1 uploads through `Media.commit_blocks`; PT-09-2 uses `marked_photo`. Accepted: the other photo-marker copies (ST-09-3, IT-09-9, IT-09-17, IT-09-1) and four `READY_SECONDS = 90`, unchanged behaviour in modules this batch does not run. |
| 8 | Low | Bug | `ctl_worker.py` `supervisor_usage` | `docker-init` with no child (the supervisor just exited) answered 500 `usage_failed`. | Fixed: 409 `service_not_running`; new host unit test. |
| 9 | Low | Spec-Gap | docs | The spec names `resource-sample` or `/metrics`; the code adds `inspect {"usage"}`, which `environment.md` did not mention. | Fixed: the Memory / CPU sampling row names it. `resource-sample` stays a 501 stub in `actions.json` for the api and daemon sampling it was planned for. |

## Checked and found fine

- File hash: BLAKE3 `derive_key` "sunnycloud file v1" over the 32-byte block hashes, as `sc_ids::rollup`; the unit test
  uses the shared known-answer vectors (0, 2 MiB, 2 MiB + 1).
- Upload wire: the start and commit members are those `wire.rs` accepts; start 200, block 204, commit 200; each block
  rolls the session expiry forward (`put_block.rs`), so the 60 s test TTL does not cut a long upload.
- DS-25: the seeded stream continues across blocks; the 32-byte `ftyp`/`isom` head sniffs as `video/mp4`.
- FD's `input.hash` is the same rolled-up file hash, so comparing it with the manifest is valid.
- `/proc`: utime/stime at indexes 11/12 after the `)`; `VmHWM` covers the run because the supervisor restarts in
  `lanes` just before; a pid change fails the case. Checked on this host with a throwaway `--init` container.
- `silence-default`: the product default is 20 s (`table.rs`); `worker_max_input_video` stays at its 10 GiB default.
- Fixture order in PT-09-3: `lanes` is torn down before `worker_variant`.
- The worker's 512 MiB memory limit: a supervisor that buffered the input would be OOM-killed, and the case would fail.
- File lengths: none over 500.
