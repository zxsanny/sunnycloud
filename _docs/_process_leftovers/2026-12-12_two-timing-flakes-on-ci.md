---
kind: process
---
# Two timing-bound tests failed once on CI (run of a821a11, a documents-only commit)

- 2026-12-12. Not caused by the pushed change.
- `sunnycloud-blobstore::barrier idle::an_uncontended_write_is_acknowledged_within_twenty_milliseconds`
  (`components/04_blobstore/tests/barrier/idle.rs:22`), rust-test (6).
- `src/web/src/lib/transfer/service.resume.test.ts`, "removes the record when the upload is cancelled" (15 s), web.
- To do: run them alone (`src/.config/nextest.toml`) or make the bound relative, never loosen the product check.
