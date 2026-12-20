# Batch Report

**Batch**: 281
**Tasks**: AZ-4724_google_drive_keep_in_sync (Keep in sync: Drive's change list followed after the first copy)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4724_google_drive_keep_in_sync | Done (contracts in `923ab826` and this batch) | 48 files | 18 new unit tests, 9 PostgreSQL tests, the routes test extended | 4 fixed in review, 2 Low accepted |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_281_loop10_review.md](reviews/batch_281_loop10_review.md): F1 (Medium, Google busy re-read every
cycle), F2 (Medium, a folder deleted here filled again), F3 (Low, two new files of one name) and F4 (Low, every copy
record loaded each minute) fixed in this batch with tests; F5 (a re-plan brings back what was deleted here) and F6 (the
change list held in memory) accepted.

## Test Suite

- `cargo test -p sunnycloud-transfer` on the final code: unit 92 (the Drive sync steps, the sync actions, the change
  page and the refused token), integration 198 passed (9 new sync tests on PostgreSQL: new, changed and trashed files;
  moves and renames; a new folder; a refused token; sync off and on; the interval and the second start; Google busy;
  a folder deleted here; one name twice).
- `cargo test -p sunnycloud-http-api`: unit 132, `it` 478 passed (the routes test covers `keep_in_sync`, `sync_on`,
  `sync_off` and `syncing`; a non-boolean `keep_in_sync` is 400). `auth_before_body` fails on macOS only
  (`/proc/self/status`), unrelated.
- `cargo test -p sunnycloud-server`: every test passes except the three `with_no_ca_loadable_*` (macOS ignores
  `SSL_CERT_FILE`), unrelated.
- `cargo test -p contracts -p sc_error -p sync-core -p sc_config`: pass (the zero-interval config test includes
  `google_drive_sync_interval`).

CI-parity: PARTIAL (macOS). Run: `cargo fmt --all --check` PASS; clippy of the seven changed crates with
`--all-targets -D warnings` (and the macOS-only allow) PASS; `check-migrations` on a fresh database PASS (31 applied,
reverted, re-applied); `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `check-licence`, `check-pinning` PASS;
web client drift: the snapshot equals `openapi_diff print` (`openapi-drift.mjs` PASS), the client regenerated. Not run:
the Linux legs (workspace clippy, coverage, `audit.sh`, the web job's own `gen:api` diff). `dev` is not pushed until
they are green on Linux.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Files changed in Drive during a long first copy | AZ-4724 ("token at the end of the first copy") | The token is taken when planning starts, so nothing in between is missed; a change already copied comes back as "already there" (D11) | clear |
| 2 | A folder moved into the chosen folders brings no changes of its own for its content | Drive change list | The folder is created here and the run planned again, which copies its content and finds moved files already there (D10) | clear |
| 3 | A Drive folder moved: are its children reported? | Drive docs (none say so) | The folder is moved here; its files follow with it, nothing re-copied (D10) | clear |
| 4 | The person moved or renamed a copy here | none | A move is followed only when Drive's place differs from the one recorded at the copy, so the person's own move stands until Drive moves the file (D13) | clear |
| 5 | The person deleted a copied folder here and Drive adds a file to it | none | Not copied: deletions here are theirs; a re-plan (refused token, new folder) brings the folder back while Drive has it (review F2, F5) | clear |
| 6 | Google busy during a sync | AZ-4724 | Waits one sync interval, the token unchanged (review F1) | clear |
| 7 | Files newly shared with the person, top-level shared files, Forms, Sites, shortcuts | AZ-4723 scope | Not followed by sync; a new run lists them (D13) | clear |
| 8 | Starting a new run while one is syncing | contract rule 2 (one active run) | 409 `import_state_conflict`; the person turns sync off or cancels first (D12) | clear |

## Commit

`[AZ-4724] Transfer: keep a Google Drive import in sync`. Body: one line + `Loop: 10`.

## Next: AZ-4724 to In Testing; then AZ-4725 (live progress frames).
