# Security audit — loop 33, small-file downloads (AZ-4785, AZ-4786)

**Date**: 2026-12-23
**Scope**: `git diff d6a22d0a..ca195d1d -- src` (daemon change applier, sync-core download, tests). Lite escalated on T2: the changed lines compare a content hash.
**Verdict**: PASS, no finding

| Area | Result |
|------|--------|
| Content check | Unchanged: every block is hashed before the sink gets it, the whole file against the revision, and `settle` compares it with the feed row before the name is given |
| Sync before the name | `seal` runs before `settle` sees the file; a failed sync never reaches `put_in_place` (test `content_that_is_not_on_the_disk_never_gets_the_name`) |
| Entry before the rename | Unchanged; still on one task and under `link.lock()` |
| A file of the user at the same path | Unchanged checks after the sync, `rename_new` never replaces (test, and the smoke walk) |
| A server that answers slowly or never | Holds at most 32 downloads and 4 places; the idle timeout (60 s) ends each, and a cancel drops its place |
| Memory | Bounded: 32 files, of them 4 with more than one block |
| Load on the server | At most 32 of the 100 streams of a connection; no new route |
| Secrets, logs, dependencies, edge | Unchanged |

Open `revisit-security` rows: none names this code.
The measuring branch `bench/loop-33-small-files` holds no secret: its server and tokens lived on a runner that is gone.
