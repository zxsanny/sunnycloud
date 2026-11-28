# Code Review Report

**Batch**: 141, AZ-3848 (media perf/security/acceptance), AZ-3849 (decoder gate S5), AZ-3850 (decoder gate S4), AZ-3862 (NVENC probe, v1.1) | **Date**: 2026-11-28 | **Verdict**: PASS_WITH_WARNINGS after one auto-fix round (one High fixed with the test change it needed; Medium and Low fixed or accepted)

Read-only agent pass on the specs and the diff, each finding checked here against the code. Operator decisions taken in
this batch (rows in `_docs/OPERATOR_TODO.md`): D5 one libvips environment for every photo format (S4-D1), D6 eight
decoders added to the codec whitelist (S5-D1), each after an independent second opinion; D2 of AZ-3862 settled by
AC-28 (`EncoderFailed`, CPU rerun); D7/D8 (NVENC sessions 1, rate cap 7M) applied as safe to accept unread; D4 (NVENC
in the image) open for v1.1.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | High | Spec-Gap/Bug | `08_media_jobs/tests/media/perf_claims.rs:76,97-102` | PT-08-1 counted empty polls as claims and drained its queue halfway through the window, so the REF-SRV case could pass with slow claims. | Fixed: only claims that return a job are measured; empty polls are counted and must be 0 in the steady window; each claimed job is released at once so the queue stays at 100,000; the perf cases moved to their own binary `tests/media_perf/`. |
| 2 | Medium | Spec-Gap | `_docs/OPERATOR_TODO.md` | AZ-3862 D1 and D3 applied against the spec letter without a row. | Fixed: rows D7 and D8, applied, with the reason and how to undo. |
| 3 | Low | Bug | `decoder/src/main.rs:77` | The start-up NVENC probe ran before the watchdog; a driver hang would keep the runner from ever binding. | Fixed: a probe deadline (30 s) logs and exits the runner (code 4) so Compose restarts it; unit tests for the deadline. |
| 4 | Low | Spec-Gap | `server/tests/pipeline_media_streams.rs:161` | The chunked 10 MiB post gets 411, AC-6 listed 422 or 413. | Fixed in the docs: AC-6 and ST-08-3 name 411 `length_required` (the route requires a declared length; refused from its head). |
| 5 | Low | Maintainability | `scripts/ci/check-decoder-image.sh:23,210` | The libheif floor (1.22.0) contradicted D5; the blocked-loader check relied on the image's ENV line. | Fixed: floor 1.23.2 in the script and `restrictions.md`; `, untrusted` or `, blocked` on a required loader fails; seeded cases for both. |
| 6 | Low | Spec-Gap | `decoder/src/image.rs` unit test, `it_whitelists.rs` | The env unit test cannot fail per format; the DS-16 tricks would be refused without the whitelists too (sniffer, demuxers not compiled). | Accepted: the container case `st_10_2_*` proves the environment per call, and `probe_facts.rs` proves the whitelist flags on every argv. |
| 7 | Low | Maintainability | `decoder/src/video.rs:74` | An unproven-GPU `EncoderFailed{1}` was indistinguishable from an encoder exit 1. | Fixed: one warning line in `gpu_gate`, asserted by the container and host tests. |
| 8 | Low | Architecture | `decoder/src/nvenc.rs:117` | Two runners sharing one socket directory would delete each other's probe folder. | Accepted: each decoder has its own socket volume in every compose file; recorded as an assumption. |

## Checked and found fine

- One photo profile: every vips child (dimensions, header, thumbnail, read-back, poster) uses `vips_env(cpu)`; ffmpeg
  and ffprobe get an empty environment.
- Whitelists: one constant feeds ffprobe and ffmpeg input options; the eight decoders match D6.
- NVENC: the gate is the first statement of `transcode`; NVENC options reach an argv only through `Encoder::Nvenc` and
  a passed probe; `nvenc = off` runs nothing; the probe is bounded (20 s wall, 1 MiB file size, own process group) and
  its folder is removed before the socket is bound.
- CI step: exact test name, `run-one-test.sh` requires exactly one pass. The `job_queue_rows` probe is fixed SQL.
- File lengths: all under 500.
