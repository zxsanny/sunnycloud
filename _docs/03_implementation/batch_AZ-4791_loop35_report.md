# Batch AZ-4791 (loop 35, branch dev): files up to 500 GiB

| Criterion | Verdict |
|---|---|
| AC-1 500 GiB accepted, one byte more refused | done |
| AC-2 the finishing request fits, own files and shares; other routes keep 4 MiB | done |
| AC-3 the server does not start with a larger setting | done (at most about 580 GiB) |
| AC-4 clients read the block list | the web has no limit on it; sync-core reads up to 24 MiB (was 16) |
| AC-5 bounded memory | done: 4 large finishing requests at a time; 12 at once took the server from 105 to 356 MB |
| AC-6 one real file above 125 GiB | **not run**: needs about 300 GB free on a computer that is not zxstation |

## Saved progress (D77)
Progress of an upload is saved in pieces of 256 blocks (`upload_session_pieces`), and only changed pieces are written.
Database log of one save, PostgreSQL 18: 879 kB before at 50 GiB, 8.8 MB at 500 GiB; 9.4 kB now. A whole 500 GiB upload: about
0.6 GB instead of 550 GB (calculated). The migration carries open uploads over; up, down and up again gave equal rows.

## Checks (2026-12-24)
- Format, layering, database gates, clippy (workspace, and the server with `vault`): clean.
- 4,945 tests of the workspace and 296 of the server with `vault`: pass. The five of `pipeline_db_restore` failed first in both runs
  because the `pg_dump` wrapper of the new test database still named the old port; with the port corrected all seven of that suite
  passed in both builds.
- Web: types, lint, unit tests; the client was generated again (only the body class changed): pass. No browser test touches this.
