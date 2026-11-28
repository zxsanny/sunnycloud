# Cumulative Review, batches 140-142, loop 1

**Batches**: 140 (AZ-3772, AZ-3847, AZ-3815), 141 (AZ-3848, AZ-3849, AZ-3850, AZ-3862), the no-ticket MVP commit `0ebc623`
(api ops on 9091), 142 (AZ-3865, AZ-3971, AZ-4007, AZ-4006) | **Date**: 2026-11-28 | **Verdict**: PASS_WITH_WARNINGS (no
Critical or High finding; the Medium finding that changes worker behaviour is a remediation task; no Architecture finding
above Low)

Scope: the union of the files of `f9645d3`, `7ad6dc9`, `0ebc623` and batch 142's change; phases 6 (cross-task
consistency) and 7 (architecture compliance). Read-only agent pass, each finding checked here against the code; the
per-batch findings are in `reviews/batch_140_loop1_review.md`, `batch_141_loop1_review.md`, `batch_142_loop1_review.md`.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Medium | Spec-Gap | `worker/src/slot_loop/watchdog.rs:84-103`, `slot_loop/config.rs:18-21,50,60`, `decoder/src/exec.rs` | The supervisor's wall watchdog uses the same job timeout as the decoder's wall and starts first, so the decoder's permanent `LimitExceeded{wall}` never arrives; the job is retried as `Unhealthy(WallLimit)` with a slot outage each time (09 §3 step 5 lists `LimitExceeded` as permanent). Verified in the code. | Remediation task AZ-4401 (todo): a margin over the sent wall so the decoder answers first; the watchdog stays as the backstop. |
| 2 | Medium | Spec-Gap | `tests/restriction-ids.md:22`, `01_solution/solution.md:82`, `architecture.md:114`, `deployment/containerization.md:72,87`, `deployment/ci_cd_pipeline.md:60`, `deployment/deployment_procedures.md:138`, `tests/security-tests.md:610`, `tests/blackbox-tests.md:492`, `epics/E-19_decoder.md:62,136` | Batch 141 raised the libheif floor to 1.23.2 (D5) in `restrictions.md` and the image check only. | Fixed: every line now says 1.23.2. |
| 3 | Medium | Maintainability | seven Rust perf suites (`07a_quota/tests/perf_hot_row.rs`, `08_media_jobs/tests/media_perf/perf_support.rs`, `server/tests/scheduler_overhead.rs`, `03_transfer`, `04_blobstore`, `06_sharing`, `07_admin` perf tests) | Seven copies of `percentile` / `host()` / `verdict`, one with another signature. | Backlog `tests-shared-perf-measurement-kit` extended to one dev-only Rust kit. |
| 4 | Low | Bug | `server/src/healthcheck.rs:15`, `dispatch.rs:38` | `sunnycloud healthcheck` still probes 9090; on zxstation it answers healthy from another project. | Gotcha extended (use the MVP status script); backlog `mvp-ops-port-leftovers`. |
| 5 | Low | Spec-Gap | `04_deploy/acceptance.md:28`, `04_deploy/mvp_exposure_review.md:12` | MVP docs still named 9090. | Fixed: 9091 in the acceptance doc; a dated note in the exposure review. |
| 6 | Low | Bug | `scripts/dev/mvp-up.sh:83-84`, `mvp-status.sh:42-43`, `worker/src/settings.rs:28-37` | Probe URLs built straight from listen addresses (`:9092` gives `http://:9092`). | Backlog `mvp-ops-port-leftovers`. |
| 7 | Low | Maintainability | `sync-core-proto/src/transfer.rs:54`, `sync-core/src/upload/mod.rs:48`, `small/wire.rs` | `import_hint` is `bool` for large files and `Option<Value>` in a batch. | Backlog `sync-import-hint-proto-type` (a shared contract type: needs an owner answer). |
| 8 | Low | Architecture | `decoder/src/config.rs:15-16,115-117`, `worker/src/settings.rs:10-11,22` | The `nvenc` on/off check is written twice. | Backlog `decoder-config-and-policy-hygiene`. |
| 9 | Low | Maintainability | `scripts/ci/decoder-suite.sh:38-42`, `sync-core/tests/real_stack/tree.rs:261,323` | Two conventions for cases that wait on an owner decision. | Backlog `test-suites-open-decision-convention`. |
| 10 | Low | Maintainability | `sync-core/tests/stack_support/ctl.rs:94-106`, `tests/consumer/stackkit.py:345` | The reset budget holds in one harness only. | Backlog `test-suites-open-decision-convention`. |
| 11 | Low | Architecture | `decoder/src/nvenc.rs:24,175`, `module-layout.md:105` | The NVENC probe uses the policy table's current version (no effect while only version 1 exists). | Backlog `decoder-config-and-policy-hygiene`. |
| 12 | Low | Spec-Gap | `decoder/src/exec.rs`, `contracts/10_decoder/decoder_protocol.md`, `components/10_decoder/description.md:35` | The per-request meaning of `limits.wall` was written only in code; an early wall refusal logs no line. | Fixed in the docs (10 §2 and a `wall-per-request` row in the contract); the log line is in backlog `decoder-config-and-policy-hygiene`. |

## Checked and fine

- The sync batch-commit body matches the server's allow-list; null or absent optional members are absent on both sides.
- The worker's output post always declares `Content-Length`, so the 411 rule never meets the real worker; lane names and `derived_max_thumb` agree across 08, 11, the server tests and `sc_config`.
- The per-job wall reaches every child spawn site of the decoder; the NVENC probe keeps its own limits; `EncoderFailed` gets the CPU rerun; the hostile-class set matches 10 §2.
- The `:9091` test-clock listener exists only in `test-clock` builds, which the MVP does not use; the test stack's 9090 probes are right for the test stack.
- No new normal dependency edge (only a `log` dev-dependency of sync-core, already in the lock); vault-core links no sunnycloud crate; no new module cycle.
- No changed source or test file is over 500 lines.
