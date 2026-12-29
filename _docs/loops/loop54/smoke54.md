# Loop 54 smoke: PostgreSQL 18.7

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29, at commit 35481b95. No page or API changed.

- [x] a database folder written by 18.6 opens under 18.7: same 18,182 rows and checksum, 166 btree indexes pass `amcheck`, a new row is written
- [x] no old digest is left in the code; pinning check passes
- [x] the full suite against the pinned 18.7 image: 5,003 of 5,003 tests, coverage 87.02 %
- [x] CI on `dev` (run 52450675922): 27 of 27 jobs, the data server's image included

Not tried: a main database and a data server's copy on different minor versions.

## For the operator

Nothing here.
