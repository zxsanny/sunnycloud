# Batch 166, AZ-4513 worker notes (copy engine of the data server)

Component 21 already had key delivery (AZ-4540) and enrolment (AZ-4511). This task adds the main server's copy source and the data server's copy engine (D22). Paths are relative to `src/components/21_data_server/` unless given in full.

## What was built, per AC

| AC | Built | Where |
|---|---|---|
| AC-1 | Held = 04's `stored_len` on the data server's volume; held files skipped, also by a fresh engine after a restart | `src/copy/walk.rs` (`plan`) |
| AC-2 | Ranges staged and synced per blob id; resume from the staged length; `offer` decides; `Rejected` drops the staged bytes | `src/copy/transfer.rs`, `src/copy/staging.rs` |
| AC-3 | Wanted = committed, plus `gc_pending` for `replaced`/`deleted`; uploads and at-once collections excluded | `src/copy/source_repo.rs` (`WANTED`, `HANDOUT`), `src/copy/source.rs` |
| AC-4 | Space limit and free-space floor checked before each file; position frozen at the first file left waiting; 04's own space refusals counted too | `src/copy/walk.rs` (`Room`), `src/copy/engine.rs` (`CopyStepReport::waiting_for_space`) |
| AC-5 | `MainUnreachable` / `Revoked`, pause doubling from `backoff_base` to `backoff_max` on the injected clock | `src/copy/engine.rs` (`copy_step`, `pause_after`) |
| AC-6 | `check_held` on the replica's record: `KeyNotHeld` counted, not fetched | `src/copy/walk.rs`, `src/copy/record_repo.rs` |
| AC-7 | Listed holders in order through `CopyLink::open_range`; next holder continues at the same byte | `src/copy/transfer.rs`, `src/copy/link.rs` |
| AC-8 | Everything per engine: id, volume, staging folder `<root>/<id>`, position, pause | `src/copy/engine.rs` |

## Tests

`tests/copy/`: real PostgreSQL 18 (one database stands for the main database and each replica), real 04 volumes, writers and keyrings (data server keys installed from the main ring through a real sealed bundle), the real `MainCopySource` behind a link double with switchable failures (`tests/copy/link.rs`), a gauge that sums the data server's real volume with a settable free figure, a manual clock (no sleeps).

| AC | Test | Outcome |
|---|---|---|
| AC-1 | `catch_up::after_a_day_off_and_a_restart_only_missing_files_are_transferred` | after uploads, a replacement and a deletion, a restarted engine fetches only the 3 new files; a further step fetches nothing |
| AC-2 | `verification::a_cut_transfer_resumes_from_the_last_byte_received_also_after_a_restart` | 10,000 bytes staged, restarted engine asks from byte 10,000, verified |
| AC-2 | `verification::wrong_bytes_are_not_counted_and_the_file_is_fetched_again` | rejected 1, not held, staging dropped; next step from byte 0, verified |
| AC-3 | `kinds::every_stored_file_but_an_upload_in_progress_is_held_when_the_copy_is_complete` | user file, preview, transcode, replaced, deleted held; upload in progress and a `derived_removed` blob never asked |
| AC-4 | `space::the_space_limit_stops_before_the_next_file_and_a_raised_limit_resumes` | 1 copied, full, 2 waiting (twice), held copy kept; raised limit copies 2 |
| AC-4 | `space::the_free_space_floor_stops_copying_keeps_held_copies_and_resumes_where_it_stopped` | same with the floor; resumes at the frozen position without asking for the held file |
| AC-5 | `outages::an_unreachable_main_server_is_retried_after_growing_pauses_and_nothing_held_is_removed` | pauses 10, 20, 40 s (no call inside), held kept, copies again after |
| AC-5 | `outages::a_refused_credential_is_reported_apart_from_an_unreachable_main_server` | `Revoked` vs `MainUnreachable`, from the list and from the holder |
| AC-6 | `waiting_for_key::a_file_under_a_missing_key_waits_without_fetching_and_is_copied_once_the_key_arrives` | waiting 1 twice, never fetched, no rejection; verified after the key bundle is installed |
| AC-7 | `sources::the_next_listed_source_takes_over_and_an_unlisted_one_is_never_asked` | failing first holder, then main; unlisted reachable holder never asked |
| AC-7 | `sources::a_source_cut_midway_hands_over_to_the_next_one_at_the_same_byte` | second holder asked from byte 25,000 |
| AC-8 | `several::one_data_server_full_off_or_revoked_leaves_the_other_copying` | one full (0 copied, 2 waiting), off, then revoked (empty list); the other copies all 4 |
| - | `source::the_wanted_list_pages_in_id_order_with_stored_lengths_and_the_main_server_as_holder` | id order, `next`, 04 stored lengths, no holder for an unavailable file |
| - | `source::stored_bytes_go_to_enrolled_data_servers_only_and_never_for_an_upload_in_progress` | range and whole bytes equal 04's; past end; revoked, unknown, uploading, damaged refused |

## Commands (from `src/` unless noted)

- `cargo clippy --locked -p sunnycloud-data-server --all-targets -- -D warnings`: exit 0
- `cargo test --locked -p sunnycloud-data-server --no-fail-fast`: 10 unit + 14 copy + 13 enrolment + 1 enrolment log + 20 key delivery + 1 key delivery log, all passed
- repo root `python3 scripts/ci/layering.py src`: 19 rules hold; `scripts/ci/check-db-gates.sh`: 5 of 5
- `Cargo.lock`: two edges (21 -> `bytes`, `futures-core`), no new package. `run-system-allowlist.txt`: `copy/source_repo.rs`, `copy/record_repo.rs`. `rustfmt --edition 2024` on the changed Rust files only.

## Choices

| Choice | Clear / unclear |
|---|---|
| `SpaceGauge` is a 21 trait; nothing in production implements it yet, because 04 exposes no volume usage (held bytes, free bytes) through `contracts` and 21 may not depend on 04 (`layering.py`). Tests use a gauge that walks the real test volume | unclear: needs a 04 operation (for example `StoredBlobs::volume_usage` or a `contracts` port) before AZ-4521 can wire it |
| Waiting for key decided by 04's `check_held` on the record (answers `KeyNotHeld` before any file read), not by `WantedBlob::master_key_id`, because the loaded key ids are not public (`MasterKeyring::holds_key` is `pub(crate)`) | clear for correctness (the record's key id is what 04 verifies against); costs one replica read per missing file |
| The record is read from the replica; a missing record (replica behind) skips the file in that step | clear |
| `copy_step` returns `CopyStepReport { summary, waiting_for_space }`; `CopyStepSummary` has no "number waiting" field | unclear: AC-4 asks for it to be reported; a contract field would carry it through `DataServerRun` |
| Main server not listed as holder while its file is marked unavailable or absent (no endless refetch of bad bytes) | clear |
| `gc_pending` with `account_deleted` / `derived_removed` not wanted (collected at once, not retained) | clear |
| Unknown, waiting or revoked data server: empty last page and `NotAvailable` (contract has no other variant) | clear |
| Every listed holder unreachable or refusing ends the step as an outage; any other per-file failure leaves the file for the next pass | clear |
| Free-space floor needs room for the file twice (staged bytes plus 04's own staged copy before its rename) | clear, conservative |
| Rejected file fetched again only in the next pass over the list, not in the same step | clear (spec: "fetched again next step"; with a short list that is the next step) |
| Position in the list and the pause are in memory (D22 allows it); a restart starts from the beginning, skipping held files by `stored_len` | clear |
| Lanes are not checked by a test (the double serves ranges at once, so overlap is not observable) | unclear: could be checked with a slow double |

## Notes for later tasks

- **AZ-4521**: wire `CopyEngine::copy_step` into `DataServerRun::copy_step` (map `CopyStepReport`), type `CopySettings` in configuration, choose the staging root on the data server's volume outside 04's blob root, implement `SpaceGauge` once 04 exposes usage, construct `FileStoredBlobs` without unavailable marks, pass the replica `Db`.
- **AZ-4516**: the HTTP `CopyLink`: `Unreachable` for connect errors, timeouts and gateway errors; `Refused` for 401/403; `NotAvailable` for 404/410; range requests within `MAX_RANGE_SIZE`.
- **AZ-4514**: staged `.part` files of files that left the wanted list stay until removed; the removal keeper may clear them. Held copies are only ever removed by AZ-4514.
- **AZ-4515**: the copy engine skips a held file without checking it; the self-check finds damage. A main file marked unavailable is listed with no holder, so a data server that holds it can offer a repair.
- **AZ-4520**: `waiting_for_key` and `waiting_for_space` are per step; a status total needs a full pass.

## Follow-up (same batch): volume usage and the number waiting for space

Both "unclear" choices above are closed.

- **Volume usage (AC-4)**: `contracts::StoredBlobs` gained `volume_usage() -> VolumeUsage { held_bytes, free_bytes }`. 04's `FileStoredBlobs` walks `blobs/<aa>/<bb>/` on the blocking pool (`src/components/04_blobstore/src/stored/usage.rs`): held = lengths of regular files named as a blob id in their own prefix folder (staged `<id>.stage-*`, parked `<id>.gc` and foreign names left out); free = `volume_space(root).available`, as the writer's floor check sees it; any read failure is `Io`. 21's `SpaceUsage` was identical, so it is replaced by `contracts::VolumeUsage`; `SpaceGauge` stays (tests set the free figure), and `StoredSpace(Arc<dyn StoredBlobs>)` is the production gauge for AZ-4521.
- **Waiting for space**: `CopyStepSummary` gained `waiting_for_space`; `CopyStepReport` is gone and `CopyEngine::copy_step` returns `CopyStepSummary`. Engine behaviour is unchanged.
- **Tests added**: 04 `tests/stored/usage.rs` (held bytes equal the installed files' sum with a staged, a parked and a foreign file beside them; free bytes > 0; an absent blob root is `Io`); 21 `tests/copy/space.rs::the_stored_space_gauge_reports_the_data_server_volumes_held_and_free_bytes` (after a copy step, `StoredSpace` reports the copied files' stored bytes).
- **Note for AZ-4521**: `volume_usage` walks the whole volume; the engine calls it once per wanted-list page that has a file to fetch. Fine for a data server's step sizes; if a volume grows to millions of files, a cached held figure may be worth a task.
