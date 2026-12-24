# Files larger than 50 GiB, up to 500 GiB

**Task**: AZ-4791_files_over_50_gib
**Name**: Files up to 500 GiB
**Complexity**: 3 points
**Dependencies**: AZ-3738, AZ-3905
**Component**: 03 transfer, 11 http_api, 13 sync_core
**Tracker**: AZ-4791
**Epic**: AZ-3643

## Problem
The server refuses files above 50 GiB. That is only the default of a setting (`max_declared_size`,
`src/shared/config/src/table.rs`), which today may be raised to about 4 PiB. But the request that finishes an upload lists the hash
of every 2 MiB block, about 67 bytes each, and its body may be at most 4 MiB (`BodyClass::Commit`,
`src/components/11_http_api/src/registry/classes.rs`). By calculation it stops fitting at about 120 GiB. A larger file would be
refused only after all its bytes were sent.

**Found before building (2026-12-24)**: each saved progress of an upload rewrites the hashes of all blocks, so one 500 GiB upload
would write about 550 GB of database log. D77 (`_docs/02_task_plans/files-over-50-gib/decisions.md`) decides that first.

## Outcome
Files up to 500 GiB upload and download by default. An operator cannot set a file size that the finishing request cannot carry.

## Acceptance Criteria
**AC-1**: With default settings a file of 500 GiB is accepted at the start of its upload, and 500 GiB plus one byte is refused
before any byte is sent.
**AC-2**: The finishing request of a file of the largest allowed size (256,000 blocks, about 17 MB) fits its body limit, for own
files and for files in a share. Other routes keep their 4 MiB limit.
**AC-3**: The server refuses to start with a `max_declared_size` above what the finishing request can carry, and names the setting.
**AC-4**: The web, desktop and phone clients read the block list of a 500 GiB file, and a file above the limit still ends with the
message "larger than the server accepts".
**AC-5**: Many finishing requests at the same time do not use unbounded memory.
**AC-6**: One real file above 125 GiB is uploaded, interrupted, resumed and downloaded once with an equal hash.

## Tests
AC-1 to AC-3 are own logic: unit tests of the limits, with a generated block list and no large file. AC-6 is run once by hand and
recorded in the batch report with the time and the server's peak memory; no large-file test joins the suites (owner, 2026-12-02).
It needs a machine with about 300 GB free, not zxstation, which holds the live Drive. Without one, AC-6 is reported as not run.

## Code sections
- `src/shared/config/src/table.rs`, `src/components/03_transfer/src/config.rs` (`MAX_DECLARED_SIZE_BOUND`).
- `src/components/11_http_api/src/registry/classes.rs`, `registry/transfer/mod.rs`, `registry/shared_uploads/mod.rs`; other routes use
  `BodyClass::Commit` too (`registry/storage_machine/mod.rs`), so raising the class for all is wrong.
- Documents that name 50 GiB: AC-4 in `acceptance_criteria.md`, `upload_service.md`, `client_protocol.md`, `01_helper_config.md`,
  `data_model.md`.

## Constraints
- The 2 MiB block and the block list format stay (ADR-004).
- 500 GiB is a proposed value, not a measured need. A larger one needs a finishing request in parts, which is another task.

## Out of scope
Faster downloads of one large file (`backlog/large-file-download-speed.md`), the browser memory runs (AZ-3952), the vault's own
100 MiB file limit.
