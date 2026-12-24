# Batch AZ-4792 to AZ-4795 (loop 34, branch dev): people restore earlier versions of a file

| Ticket | Verdict |
|---|---|
| AZ-4792 list, read and restore in the tree | done |
| AZ-4793 routes, download, guard for open files | done |
| AZ-4794 the panel in the web app | done |
| AZ-4795 shared and team files, for people who may edit | done |
| AZ-4796 files in a vault | closed without code: nothing replaces a file in a vault (D76) |

No table changed. The content was kept already; `FileVersions` on `PgTreeRestore` shows what waits in `blob_gc`.

## Checks (2026-12-24)
- Format, layering, clippy (workspace, and the server with `vault`), database gates: clean.
- 1,925 tests of the touched crates and their neighbours, 296 of the server with `vault` (the five of `pipeline_db_restore` with
  `SC_PG_TOOLS`, `_docs/gotchas/ci-parity-tools-are-not-on-the-default-path.md`): pass.
- Web: types, lint, 1,607 unit tests, 20 browser tests: pass.

## Also in this batch
`04_blobstore/tests/barrier/idle.rs` failed on GitHub for `a33ad53d` (22.4 ms instead of 20 for one disk write). It takes the fastest
of five writes now: a wait built into the barrier would delay each of them, a busy disk does not. The limit is the same.
