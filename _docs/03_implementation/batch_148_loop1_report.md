# Batch 148, loop 1: AZ-3950, AZ-3956

**Batch**: 148
**Tasks**: AZ-3950_playwright_web_harness, AZ-3956_design_tokens_components
**Date**: 2026-11-29
**Tracker**: AZ-3950, AZ-3956 → In Testing after the commit (read back)
**Last cumulative review**: batches 143-145 (146-148 is due now)

Two parallel workers (harness: `src/web/tests/e2e`, `tests/`; design: `src/web/src`, `src/web/tests` outside e2e). The
harness needed a `browsers` service and a `web` profile that no task had built (the spec's "E-31/c05"); the parent folded
them into AZ-3950 (decision D18). One review fix round each; the design worker's browser cases were built by the harness
worker on the new profile.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-3950 | Done | web profile full run: 69 PASS, 0 FAIL, 2 NOT-RUN(NO-SERVICE), Safari 2 NOT-RUN(HW-DEVICE); Caddy-down self-test PASS | FT-P-79 step 3 server half: the version gate cannot be enabled (backlog `version-gate-update-url-config`) |
| AZ-3956 | Done | vitest 921 PASS; `design.spec.ts`, `design-shell.spec.ts` PASS (Chromium, Firefox) | owner decision D17 (contrast of three colour pairs) |

## What was built

- **AZ-3950**: see the spec's Status section: `browsers` service (Playwright 1.65.0 image pinned by digest, read-only,
  no capabilities, host uid), per-engine trust of Caddy's CA (Chromium pins the intermediate's SPKI, which ignores any
  certificate error for that chain; the global setup's Node TLS check verifies chain and host name), accounts per test
  with purge, route-interception faults, heap sampler, Safari runner, collectors, heartbeat, Caddy-down self-test;
  AZ-3935's browser legs (IT-16-9, IT-16-13, IT-16-14, FT-P-79 steps 4-5, AC-10 reload) now PASS.
- **AZ-3956**: see the spec's Status section.

## Code Review Verdict

`reviews/batch_148_loop1_review.md`: FAIL on one High (the AZ-3956 browser cases were neither built nor recorded);
after one fix round per worker PASS_WITH_WARNINGS.

## Decisions

| id | question | outcome |
|----|----------|---------|
| D17 | Three colour pairs below DESIGN's 4.5:1 | open (OPERATOR_TODO) |
| D18 | Faults by route interception; the harness adds the `browsers` service | applied, safe to accept unread (`_docs/02_task_plans/az-3950-web-harness/decisions.md`) |

## Test Suite

- No Rust changed in this batch. CI-parity for the changed parts: the `web-ci.sh` steps one by one (lint, typecheck
  900 files, vitest 921, a scratch `--outDir` build, server-document drift, generated-client check) PASS;
  `check-pinning`, `check-licence`, `check-no-sql-now` PASS; `shellcheck -S warning` on `tests/run.sh` and
  `run-in-container.sh` clean. The web profile full run above. `src/web/dist` (the live MVP site) untouched.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The minimum client version cannot be enabled (`serve` passes `update_url: None`, no key) | AC-64, FT-P-79 | Backlog `version-gate-update-url-config` (high) | clear |
| 2 | No task built the `browsers` service or a fault proxy | AZ-3950 | D18 | clear |
| 3 | Contrast of three approved colour pairs | DESIGN §2 | D17 | unclear (owner) |
| 4 | Mockup nav items without a destination ("Shared links"; "Devices" anchor not scrolled) left out | 16 | Noted in `pages/shell/nav.ts` | clear |
| 5 | DESIGN and mockup disagree on chip text and empty-state art size; Code weight 500 not loaded | DESIGN §3, §5, §6 | Recorded in the design worker's report; no change | clear |
| 6 | Firefox writes memory reports to `/tmp`, not `MOZ_UPLOAD_DIR` | — | Handled in `heap.ts` | clear |

## Commit

`[AZ-3950] [AZ-3956] Web test profile and harness; design system gaps`. Body: one line + `Loop: 1`.

## Next

Cumulative review of batches 146-148; then the next web page tasks (AZ-3936 sign-in and setup pages, AZ-3937 account,
AZ-3938 file browser), each starting with a gap analysis against what the MVP built.
