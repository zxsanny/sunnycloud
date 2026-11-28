# Batch 141, loop 1: AZ-3848, AZ-3849, AZ-3850, AZ-3862

**Batch**: 141
**Tasks**: AZ-3848_media_perf_security_acceptance, AZ-3849_decoder_s5_whitelist_hdr_spike, AZ-3850_decoder_s4_heic_stubs_spike, AZ-3862_decoder_nvenc_probe
**Date**: 2026-11-28
**Tracker**: all four → In Testing after the commit (read back)
**Last cumulative review**: batches 137-139 (the next is due with batch 142: 140-142)

Two parallel workers with disjoint owned paths (08 tests and media suite; the decoder), their own cargo target folders
and their own decoder image tag (`sunnycloud-decoder:w141`); the parent applied the shared-file changes, the
decisions, a compile fix outside the decoder and the review fixes.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-3848 | Done | `media-api` 132 + new `media_perf` binary 4 (+2 NOT-RUN(HW-REF)); server `pipeline_media_security` 3, `pipeline_media_streams` 1 (+1 in `pipelines-large`, +1 NOT-RUN(HW-REF)); AT-08-1 3 pass on core | PT-08-1 bounds REF-SRV only |
| AZ-3849 | Done (gate S5 decided) | decoder container suite 55 of 55; `it_whitelists` 18 clips pass, AVI and DS-16 tricks refused | HDR budget NOT-RUN(HW-REF) |
| AZ-3850 | Done (gate S4 decided) | ST-10-2 container case; HEIC renders with the block on | HEIC timing informational (not REF hardware) |
| AZ-3862 | Done (v1.1, off by default) | `it_nvenc` 3, host `nvenc_probe` 2, unit tests | AC-3 on a GPU NOT-RUN(H-GPU): no container toolkit, no `h264_nvenc` in the image (D4 open) |

## What was built

- **AZ-3848**: ST-08-1..4 and PT-08-1..3 at the port and over the wire, AT-08-1 on the stack (a bulk import by one
  account, interactive photos by another; each interactive photo is ready before any earlier bulk job is claimed;
  320 px WebP thumbs with sides swapped for orientations 6 and 8). e2e-ctl probe `job_queue_rows`; CI
  `pipelines-large` step for the 1 GiB PT-08-3 case.
- **AZ-3849 / AZ-3850**: spike records under `_docs/03_implementation/spikes/`; the clip and red-team matrix, progress
  under `-protocol_whitelist file`, HDR chain A kept (measured), HEIC timing, option strings. Decisions: **D6** eight
  decoders added to `CODEC_WHITELIST` (SRT/ASS in MKV, PCM in MOV, both byte orders); **D5** one libvips environment
  (`VIPS_BLOCK_UNTRUSTED=1`) for every photo format, HEIC included (`restrictions.md`, ADR-009 and every doc that
  named a separate HEIC profile reworded; the fact card's misread corrected); libheif floor 1.23.2;
  `check-decoder-image.sh` fails on a required loader shown untrusted or blocked.
- **AZ-3862**: `nvenc = on` runs one real test encode at start (bounded, its folder removed before the socket is
  bound, a 30 s deadline that exits the runner on a driver hang), reports it in `hello`, and an `Nvenc` plan on a
  runner whose probe failed answers `EncoderFailed{1}` with a warning line, so the supervisor reruns on CPU (settled
  by AC-28). D7 one session, D8 rate cap 7M (applied as safe to accept unread).

## Code Review Verdict

PASS_WITH_WARNINGS after one auto-fix round: `reviews/batch_141_loop1_review.md`. Fixed: PT-08-1 counted empty polls
and drained its queue (High); D1/D3 rows; the probe deadline; 411 in AC-6/ST-08-3; the libheif floor and the
untrusted-loader check; the refusal log line. Accepted with reasons: two test-strength notes, one architecture
assumption.

## Test Suite

- CI-parity: PASS. `rust-lint.sh` all 9 steps (after one fix: `src/worker/tests/decoder_support/runner.rs` built a
  `RunnerConfig` without the new `nvenc` field, which only the workspace clippy saw). Whole workspace under llvm-cov:
  4,443 tests, 4,438 passed, 5 failed under load 30-75 (`queue_claim::twenty_concurrent_claimers_...`,
  `purge_load::pt_07_2_functional_...`, `budget::it_07_11_...`, `usage_concurrency::a_thousand_concurrent_...`
  (SQLSTATE 57014 at load 75), `db_collector::registering_..._twice` (SQLSTATE XX000 "tuple concurrently updated" on a
  cluster-wide role, local tests share one server)); each passed alone (the tree case and the collector three times).
  Decoder and media crates re-measured on the final code: 413 passed. Vault, test-clock and http-api test-clock steps
  green. Merged-lcov coverage gate OK: 92.18% overall, every critical path at or above its floor.
- Core stack, full: 136 passed, 2 failed, 9 NOT-RUN with a code. The two failures were environmental and pass on a
  rerun of their modules (6 of 6): PT-12-1's web session expired during a slower DS-11 generation (the 15 min access
  token; the generator now renews the session on a 401 like the web client, Discovered row 8), and a share-link
  teardown's golden reset timed out at load 63. AT-08-1 3 pass; PT-12-2, AT-07a-1/2 pass. PT-12-1 on this host:
  `serve` ready 2.1 s, user list 0.27 s, `doctor` 14.6 s (target 60), api memory 28 MiB.
- H2 worker suite, whole (`selftests suites/worker`) on the final decoder: 132 passed, 0 failed, 7 NOT-RUN with a code.
  Measured here: PT-09-1 6.49 jobs/s, 54 ms per job above FD, peak RSS 30.7 MiB; PT-09-2 ratio 2.08; PT-09-3 peak RSS
  16.1 MiB for 1 GiB.
- Final tree: `rust-lint.sh` all 9 steps again after the last review fixes; pinning 0; e2e-ctl host tests OK;
  consumer unit selftests 55 passed.
- Decoder (worker runs): `decoder-runner` 246 passed; `test-freeze` lib 139; container suite 55 of 55;
  `check-decoder-image.sh` all properties on the image; its own tests: the good record passes, 47 seeded records fail
  as expected. `image_render::a_heic_with_a_rotation_transform_comes_out_upright` failed once (`OutputInvalid`)
  during a worker run and then passed 23 times (8 by the worker, 15 here at load 42).
- Environment: the stack could not start at first (Docker had no free network address range); unused networks were
  pruned with the operator's approval (gotcha `docker-network-address-pools-run-out`).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | ffmpeg 9.1 refuses MKV with SRT/ASS and MOV with PCM as a whole. | AZ-3849 AC-1 | D6: added (operator). | clear (decided) |
| 2 | One unlisted decoder fails the whole clip (AC-3/DTS audio, PGS subtitles, ALAC). | 10 risk 4 | Backlog spike `decoder-compile-only-whitelisted-decoders`. | unclear |
| 3 | The separate HEIC profile rested on a misread of libvips. | AZ-3850 AC-3 | D5: one profile (operator). | clear (decided) |
| 4 | The spec's NVENC flags exceed 10 Mbit/s; one encode cannot measure a session limit; an unprobed Nvenc plan answered `Unsupported`. | AZ-3862 AC-2/AC-3 | D8 7M cap, D7 one session, D2 `EncoderFailed` (AC-28). | clear |
| 5 | A WebP followed by 1 MiB of trailing bytes is stored under the 5 MiB cap (only the head is sniffed). | AZ-3848 AC-6 | Owner: check the RIFF size against the body length? | unclear |
| 6 | PT-08-1's "at most 20 connections" is met by a 20-connection claim pool; the product default `db_pool_max` is 50. | PT-08-1 | Owner: a limit to configure or to measure? | unclear |
| 7 | The `decoder_format_whitelist`/`decoder_codec_whitelist` settings are declared but never read. | 01 config, 10 §6 | Backlog `config-remove-dead-decoder-whitelist-keys`. | clear |
| 8 | The DS-11 generator outlived the 15 min access token on a loaded host (401 on a staged upload). | AZ-3815 PT-12-1 | The generator renews the session once on a 401 (`/api/v1/auth/session-renewals`), serialised across its workers. | clear |
| 9 | AT-08-1 judges "no bulk claimed before it" from repeated probes; an overtake between two probes is not seen. | AT-08-1 | Accepted; PT-08-2 proves the ordering exactly at the port. | clear |

## Next

Batch 142 (the next ready tasks), then the cumulative review of batches 140-142.
