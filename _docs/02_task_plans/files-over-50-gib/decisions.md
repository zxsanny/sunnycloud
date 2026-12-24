### D77: how the progress of a very large upload is saved

**Needs attention because**: a new table, and the cost of a promise (AC-3: at most 16 MiB is sent again)
**Came up in**: AZ-4791, before any code. The task names the request limits only.
**Evidence**: every 8 MiB or 1 s a checkpoint rewrites the hashes of all blocks of the file
(`src/components/03_transfer/src/session_repo.rs`, `CHECKPOINT`; `checkpoint_bytes`, `src/shared/config/src/table.rs`).
Measured on PostgreSQL 18, zxstation, 2026-12-24, ten saves each:

| File | Database log per save | Time per save | Log for the whole upload (calculated) |
|---|---|---|---|
| 50 GiB, today's limit | 0.9 MB | 2.6 ms | about 6 GB |
| 500 GiB | 8.8 MB | 28.8 ms | about 550 GB |
| 500 GiB, only the changed piece of 1,024 blocks | 35 kB | 0.1 ms | about 2 GB |

| | A: save only the changed pieces | B: raise the limit to 100 GiB only | C: save less often for large files |
|---|---|---|---|
| What people get | files up to 500 GiB | files up to 100 GiB, about 23 GB of log each | up to 500 GiB; after a crash of the server hundreds of MiB are sent again |
| Work | a table for the pieces, about 5 points more | the limits only | a rule in the checkpoint policy; AC-3 is weakened |
| Reversible | yes; open uploads end with the change back | yes | yes |

**Recommendation**: A
**Second opinion**: not taken; the owner chose from the measured numbers
**Outcome**: A (owner, 2026-12-24: "Save only changes")

Also found: the desktop and phone clients refuse an answer above 16 MiB (`src/sync-core/src/http_transport.rs`, `MAX_BODY_BYTES`), and
the block list of 500 GiB takes about 17 MB. It has to be raised with the limits.
