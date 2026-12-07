# Batch Report

**Batch**: 172
**Tasks**: AZ-4568_release_compose_listeners_init_seccomp, AZ-4569_load_sensitive_tests
**Date**: 2026-12-07
**Tracker**: AZ-4568, AZ-4569 → In Testing (read back after the commit)
**Last cumulative review**: batches 167-170 (Step 14.5 is due after batch 173)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4568_release_compose_listeners_init_seccomp | Done | 5 files | `docker compose config` of base and base + rig overlay parse; merged rig config differs only by `SUNNYCLOUD_INTERNAL_ADDR` / `SUNNYCLOUD_OPS_ADDR`; `check-pinning.sh` pass | Not run: a plain release stack with Caddy on 80/443 (no host with those ports free); the next rig deploy runs the listener change |
| AZ-4569_load_sensitive_tests | Done | 5 files | decoder-runner 246 pass / 42 skipped; sync-feed 92 pass; server 271 pass, 5 fail (`pipeline_db_restore`: no `pg_dump` on this host, unrelated) | None |

Per AC (AZ-4569): AC-1 containment test in the run-alone group (bound unchanged); AC-2 cause named: the test pool's 5 s acquire timeout (`PoolTimedOut` → `Unavailable`, reproduced with a 20 ms timeout), the test's pool now waits `HANG_GUARD`; AC-3 the helper skips `Alive` (allowed by `decoder_protocol.md:43`, sent during a job, `connection.rs:314-326`); AC-4 `probe_bounds` compares the CPU time of the reaped tools (best of five), proven to fail with a decoding `vipsheader`, and leaves the run-alone group; AC-5 both `pg_stat_activity` polls filter on `datname = current_database()`.

## Code Review Verdict: PASS

Low-effort diff review of the non-test changes: no findings. Test hunks read by the parent.

## Test Suite

CI-parity: PASS — `scripts/ci/rust-lint.sh` (9/9), `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, feature legs (581 pass, 0 fail), `scripts/ci/check-coverage.sh` (3,939 run, 3,939 pass, 67 skipped; overall 90.37 %, every critical path at or above its floor). psql, pg_dump and pg_restore through the docker-exec wrappers of gotcha `ci-parity-tools-are-not-on-the-default-path`. Not run: `decoder-suite.sh` (container images; only host-run decoder tests changed, owner direction 2026-12-02).


## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | A probe that decoded only JPEG would cost about 45 ms of CPU, under the 80 ms margin, so `probe_bounds` would not catch it (the old 150 ms wall margin missed it too); PNG, WebP and HEIC decodes are caught | AZ-4569 AC-4 | accepted as is; a costlier JPEG pattern would close it | clear |
| 2 | `containment` still asserts a 1 s wall bound: running alone removes our own suite's load, not other projects' load on the shared host | AZ-4569 AC-1 | kept the documented bound (product requirement); revisit only if it fails again | clear |
| 3 | `src/decoder/` holds about 1,000 stray `default_*.profraw` files (ignored by git) from a coverage run that writes into the crate folder | none | clean-up or `LLVM_PROFILE_FILE` in the coverage script; hygiene | clear |
| 4 | The release bundle list lives in `_docs/02_document/deployment/ci_cd_pipeline.md:114`, not `_docs/04_deploy/` as the spec said | AZ-4568 AC-4 | edited where it lives | clear |

## Commit

`[AZ-4568] [AZ-4569] Release compose listeners, load-proof tests`

## Next Batch: none buildable in `todo/`; the rest waits for N5, N7, N8, N9 or devices
