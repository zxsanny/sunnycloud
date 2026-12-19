---
kind: process
timestamp: 2026-12-19T12:30Z
---
# The blobstore defaults test still expects a 7-day retention

**Blocked action**: none; found in loop 5 (AZ-4709) while running the whole workspace suite on `origin/dev` at
bdebfeb6 plus the loop's change, which does not touch retention.

**What fails**: `sunnycloud-blobstore` test `config::the_section_takes_the_table_defaults`
(`src/components/04_blobstore/tests/blobstore/config.rs:133`): `config.retention` is 2,592,000,000 ms (30 days) and the
test expects 604,800,000 ms (7 days). AZ-4698 (batch 268, 94a08ee1) made the retention default 30 days for the user
trash and left this expectation.

**Replay**: change the first expected value to `2_592_000_000` (or read it from the AZ-4698 decision), run
`cargo nextest run -p sunnycloud-blobstore -E 'test(the_section_takes_the_table_defaults)'`.
