# Batch Report

**Batch**: 275
**Tasks**: AZ-4718_admin_folder_import
**Date**: 2026-12-19
**Tracker**: AZ-4718 → In Testing (read back)
**Last cumulative review**: batches 271-274

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4718_admin_folder_import | Done | 15 source files (4 new) | 8/8 planner unit tests; 54/54 server unit; 5/5 command tree | None open |

What it adds: `sunnycloud admin import <FOLDER> --account <ID> [--into <PATH>]`. The CLI walks the folder (lstat, links
listed and never followed). 03 transfer's new `FolderImport` port plans the run against the person's tree and space
(`import/plan.rs`, pure), creates the missing folders, and writes one file at a time through the existing upload and
commit path (`import/write.rs`: device label `import`, the source mtime, `import_hint`). Wiring in `root/domain.rs`.
Contract: `_docs/02_document/contracts/03_transfer/folder_import.md`; command row in `operator_command_surface.md` 1.6.0;
rig runbook § Import a folder.

## Code Review Verdict: PASS (after auto-fix)

`/code-review` at high effort found 8 issues; all 8 were fixed in this batch (auto-fix matrix: High Bug, Low/Medium):

| # | Finding | Fix |
|---|---------|-----|
| 1 | A commit receipt of an earlier run (48 h TTL) made a re-import after a delete, or into another `--into`, report files imported while writing nothing | The key covers the folder and the replaced revision; a `NothingToSend` for a planned file retries under a fresh key |
| 2 | The walk dropped entries it could not read, and an unreadable source root gave an empty successful run | Entry errors become `Unreadable` skips; an unreadable root is a usage error |
| 3 | No progress line and no Ctrl-C during the walk, the plan and the folder creation (IMP-7) | Phase lines and a ticker in every phase; SIGINT stops before the files |
| 4 | A resumed session whose stored blocks no longer match stopped the whole run | Aborted and skipped as changed |
| 5 | A run stopped by a refusal lost its counts | The totals and skips print before the refusal |
| 6 | Ordinary refusals had the code `internal` | `quota_exceeded`, `free_space_floor`, `overloaded`, `edited_since`, `account_not_active` |
| 7 | `bytes_written` counted bytes read | Renamed `bytes_read` |
| 8 | An interrupted run's last line said all files were done | It shows the files handled |

## Test Suite

- Focused: `cargo test -p sunnycloud-transfer --lib import` 8 passed; `cargo test -p sunnycloud-server --lib --test command_tree` 59 passed
- CI-parity: see below
- Database paths (`PgFolderImport`, the CLI walk) have no automated test by the owner's rule (core business logic only, 2026-12-02); they are checked by a real import on the local stack at the loop's smoke step (IMP-1..IMP-8)

CI-parity: PARTIAL at merge hand-off. Passed: `rust-lint.sh` (fmt, every clippy leg, roles + migrations + sqlx offline data, on a private PG 18), `audit.sh`, `check-pinning.sh`, `check-licence.sh`, `check-no-sql-now.sh`, `check-db-gates.sh`, `check-audit-sql.sh`, `cargo test -p sunnycloud-server --features vault --tests`, `--features test-clock --tests`, `cargo test -p sunnycloud-http-api --features test-clock --lib test_hold`. Still running when the operator asked to push and merge: `check-coverage.sh`; the main session's merge gate runs it again.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The api container has no mount for a host folder, so the import cannot read rig's disk from `exec api` | AZ-4718 "beside a running serve" | Runbook: `docker compose run --rm --no-deps -v <folder>:/import:ro api admin import /import …`; files readable by uid 10001 | clear (the spec places the command on the server; the mount is how the container reaches it) |
| 2 | A commit receipt of an earlier run under the same key answers `NothingToSend` for 48 h | none | Fresh key for a planned file (review finding 1) | clear (a planned file is by definition not there) |
| 3 | The spec wrote `--user`; every other admin command takes `--account` | AZ-4718 Description | `--account`, docs updated | clear (`commands/admin.rs` convention) |
| 4 | The upload session cap is shared with the person's devices: a run during heavy device uploads can be refused | none | Refusal `Busy` (`overloaded`) stops the run; re-run continues | clear (decisions.md risk list: one file at a time) |
| 5 | Devices see imported files only at their next read (no in-process feed wake from the CLI process) | none | Within the 55 s long-poll timeout; documented in the contract | clear |

## Commit

`[AZ-4718] Admin import of a server folder into a person's files`, body one line + `Loop: 9`.

## Next Batch: All tasks complete
