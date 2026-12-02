# The MVP edge (`Caddyfile.mvp`) takes the release Caddyfile's hardening

**Task**: AZ-4442_mvp_caddyfile_follows_release_hardening
**Name**: The MVP edge (`Caddyfile.mvp`) takes the release Caddyfile's hardening
**Description**: The MVP edge (`Caddyfile.mvp`) takes the release Caddyfile's hardening
**Complexity**: 3 points
**Dependencies**: AZ-4435, AZ-4420
**Component**: deploy (MVP edge)
**Tracker**: AZ-4442
**Epic**: AZ-3621
**Note**: WAIVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): the `deploy/tests/check-caddyfile.sh` check of `Caddyfile.mvp` was deleted; verified by use on the rig.
**Ref**: backlog `mvp-caddyfile-follows-release-hardening`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `mvp-caddyfile-follows-release-hardening`

## Problem
The live MVP edge `deploy/compose/Caddyfile.mvp` (drive.zxsanny.com) predates two fixes of the release file (batch 146):
its `/api` routes use `path` matchers, which ignore case, decode `%XX` and merge slashes, so `/API/...`, `/%61pi/...` or
`//api/...` reach the API with no CSP (the MVP API serves no HTML, so today they get a JSON 404); and (fixed in batch 156,
AZ-4435: its CSP now equals `deploy/compose/csp.txt`, including `object-src 'none'`; the edge takes it at the next reload). It also has no response timeout on the realtime route.

## Outcome
`Caddyfile.mvp` matches `/api` and `/api/v1/realtime` on the raw URI as the release file does, carries the 16 §5 string,
and the realtime route has `response_header_timeout 60s`; `deploy/tests/check-caddyfile.sh` (with `CADDYFILE=`) or an
equivalent check covers it; the MVP edge is reloaded once, with the operator's OK.

## Code sections
`deploy/compose/Caddyfile.mvp`, `deploy/compose/compose.mvp.yml`, `_docs/04_deploy/mvp_runbook.md`.

## Acceptance checks
After the reload, `/API/x` on drive.zxsanny.com carries the CSP, `/api/v1/server-info` none, and the WebSocket still connects.

## Needs
The operator's OK to reload the live MVP edge.

## Constraints
Never restart `sunnycloud-mvp-*` without that OK.

## Added by the cumulative review of batches 152-154 (C11)
`deploy/compose/Caddyfile.mvp` has no `encode`: take the release Caddyfile's `encode zstd gzip` on the web `handle` only (AZ-4420), never on `/api`, and pin it in `deploy/tests/check-caddyfile.sh`.

## Operator OK (2026-12-02)
The operator answered "yes ok on all" to the open approvals: the live MVP edge may be reloaded (`Caddyfile.mvp`) and restarted once with the new web mount. The parent does both after the checks, once, in the runbook's order; a worker never touches the live stack.

