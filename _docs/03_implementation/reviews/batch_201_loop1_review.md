# Code Review Report
**Batch**: AZ-3906 | **Date**: 2026-12-11 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | High (fixed) | Architecture | `change_applier/mod.rs` | `ChangeApplier::merge` made a cycle with `first_sync` |
| 2 | Medium (fixed) | Maintainability | `pair_worker/tests/server.rs` | Over 500 lines after the new failures of the fake server |
| 3 | Medium (fixed) | Bug | `pair_worker/changes.rs`, `folder` | A folder the server lost was made again under its escaped name |
| 4 | Low | Performance | `first_sync/mod.rs`, `rows` | Two index lookups per listed node |

### Finding Details
**F1**: `FirstSyncMerger` is now an object of its own that shares `ApplierSetup`; nothing in `change_applier` knows it.

**F2**: the failures moved to `tests/faults.rs`, what another device does to `tests/feed.rs`.

**F3**: covered by `a_folder_the_server_lost_gets_the_name_it_had_there`.

**F4**: indexed lookups in the local SQLite file, about 20 microseconds per node and only during a merge. Left as it is.
