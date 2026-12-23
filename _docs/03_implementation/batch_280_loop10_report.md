# Batch Report

**Batch**: 280
**Tasks**: AZ-4723_google_drive_import_job (the plan, the space check, the background job, three routes)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4723_google_drive_import_job | Done (contracts in `6d78bd90` and this batch) | 61 files | 18 new unit tests, 9 PostgreSQL tests, 5 HTTP tests | 2 fixed in review, 1 Low accepted |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_280_loop10_review.md](reviews/batch_280_loop10_review.md): F1 (High, a refused listing looped) and F2
(Medium, a cancel overwritten with done) fixed in this batch; F3 (Low, the space check after the start) accepted.

## Test Suite

- `cargo test -p sunnycloud-transfer`: unit 74 + the Drive unit tests, integration 189 passed (9 new Drive tests on
  PostgreSQL, the erase, migration and RLS tests included).
- `cargo test -p sunnycloud-http-api`: unit 132, `it` 478 passed (5 new route tests; the CSRF, IDOR and document
  matrices include the three routes). `auth_before_body` fails on macOS only (`/proc/self/status`), unrelated.
- `cargo test -p sunnycloud-server`: every test passes except the three `with_no_ca_loadable_*` (macOS ignores
  `SSL_CERT_FILE`); `composition_scheduling` lists the Drive job on its own interval key.
- `cargo test -p contracts -p sc_error -p sync-core -p sc_config`: pass.

CI-parity: PARTIAL (macOS). Run: `cargo fmt --all --check` PASS; clippy of the seven changed crates with
`--all-targets -D warnings` (and the macOS-only allow) PASS; `check-migrations` on a fresh database PASS (30 applied,
reverted, re-applied); `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `check-licence`, `check-pinning` PASS;
web client drift: the snapshot equals `openapi_diff print` (`openapi-drift.mjs` PASS) and the client was regenerated
with the calibrated generator (it first reproduced the committed client byte for byte). Not run: the Linux legs
(workspace clippy, coverage, `audit.sh`, the web job's own `gen:api` diff). `dev` is not pushed until they are green
on Linux.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Listing a large Drive takes minutes, longer than a request may wait | AZ-4723 outcome, space check | `POST` answers 201 at once; the job ends the run `failed: no_space` with both numbers before any copy (D4, review F3) | clear |
| 2 | The server stops while a file is committing | AZ-4723 outcome, restart | The file is stored `writing`; after the restart it is counted when its commit landed and copied again otherwise (D2) | clear |
| 3 | Google refuses the listing or answers in an unreadable shape | none | The run ends `failed: listing_refused`; Google busy waits for the next cycle (D9, review F1) | clear |
| 4 | A file Google refuses (owner blocks downloads, export over 10 MB, removed meanwhile) | AZ-4723 outcome, skipped reasons | Skipped with its reason; the run goes on | clear |
| 5 | The person disconnects while a revoke at Google fails | AZ-4722 / AZ-4723 | The job asks 01 for a token at each claim: the run ends `disconnected` within one cycle (D5) | clear |
| 6 | The person changes a file in the target during the run | folder import rule | `import_file` writes a conflict copy beside it; no copy record, so a later run compares again | clear |
| 7 | The account is erased with runs in its tables | AC-27 (erase within 15 min) | 03's `erase_batch` deletes run files, copies and runs within its row limit | clear |
| 8 | `GET …/runs/current` before any run | AZ-4723 routes | 404 `not_found`; the active run first, else the latest (D7) | clear |

## Commit

`[AZ-4723] Contracts: a refused Drive listing fails the run`, then `[AZ-4723] Transfer: Google Drive import job and
run routes`. Body: one line + `Loop: 10`.

## Next: AZ-4723 to In Testing; then AZ-4724 (keep in sync).
