# Batch 168, AZ-4515 worker notes (repair in both directions)

Component 21 already had the copy engine (AZ-4513) and the removal keeper (AZ-4514). This task adds the main server's repair needs and repair intake, and two more steps of the data server's copy engine: the repair step and the self-check. Paths are relative to `src/components/21_data_server/` unless given in full.

## What was built, per AC

| AC | Built | Where |
|---|---|---|
| AC-1 | `CopySource::needs_repair`: committed files marked unavailable, paged, enrolled data servers only. `MainRepairIntake::offer`: record read while still committed and marked, then 04's `offer` (installs only a passing candidate when the held file fails; clears the mark); `Installed` audited `blob_repaired` (subject blob, detail `data_server`). `repair_step` offers each held copy that passes `check_held` | `src/copy/source.rs`, `src/copy/source_repo.rs`, `src/copy/intake.rs`, `src/copy/repair.rs` |
| AC-2 | `self_check_step`: held ids from 04 (`held_ids`), at most `limit` and `check_budget` bytes per step; `Failed` or unreadable is damaged and fetched again through `copy/transfer.rs` (holders and stored length from the wanted list); counts only once 04 installed it. A gone copy is the copy step's (already fetched again there) | `src/copy/self_check.rs`, `src/copy/engine.rs` |
| AC-3 | A damaged copy with no listed holder or no delivering holder stays, logged `damaged copy not repaired` with ids; a failing copy is never offered; nothing deleted | `src/copy/self_check.rs`, `src/copy/repair.rs` |
| AC-4 | `NotEligible` for a file not committed and marked, already repaired, or an unknown sender; `Rejected` for a failing candidate; offers serialized by a mutex in the intake | `src/copy/intake.rs`, `src/copy/source_repo.rs` (`REPAIRABLE`) |
| AC-5 | The repair step shares the copy engine's pause (`MainUnreachable`/`Revoked`, backoff); the self-check checks during a pause and fetches nothing | `src/copy/engine.rs` |
| AC-6 | Needs and intake take `committed` rows only; the self-check and the repair step read the record only of a file the main server keeps (`record_repo::kept_record`) | `src/copy/source_repo.rs`, `src/copy/record_repo.rs` |
| AC-7 | `KeyNotHeld`: counted `waiting_for_key` by the self-check, never fetched, never offered by the repair step | `src/copy/self_check.rs`, `src/copy/repair.rs` |

Also: `CopyLink::repair_needs`, `CopyLink::offer_repair`, `LinkError::NotEligible`; `CopySettings::check_budget` (512 MiB default); `SelfCheckSummary::refetched` (contract); `RepairNeed`, `RepairPage` (contract); `fault::blob_event` (log lines with data server and blob ids); `Shared::create_staging` (walk and self-check share it); `StepError::from_link` takes the failure text.

Audit kind `blob_repaired`: `src/shared/audit/src/event.rs` (`AuditEventKind::BlobRepaired`, 15 kinds), migration `src/migrations/20261206120000_add_audit_blob_repaired_event.{up,down}.sql` (swaps `audit_log_event_check` in one `ALTER TABLE`; the down restores the 14 kinds `NOT VALID`, so rows already written stay).

## Tests (`tests/repair/`, real PostgreSQL via `sc_testdb`, real 04 volumes and keyrings, the copy tests' link double extended with the real intake)

| AC | Test | Outcome |
|---|---|---|
| AC-1 | `main_repaired::a_damaged_and_a_missing_main_file_are_repaired_from_a_data_server_and_audited_with_its_id` | both repaired, same stored bytes, marks cleared, one audit row each with the data server id, needs empty |
| AC-2 | `self_check::a_flipped_bit_in_a_copy_is_found_and_the_copy_is_fetched_again_from_the_main_server` | damaged 1, refetched 1, only that file fetched, next pass clean |
| AC-2 | `self_check::a_damaged_copy_counts_again_only_after_a_fetched_copy_passed_verification` | wrong fetched bytes leave the damaged copy untouched; next pass repairs it |
| AC-2 | `self_check::a_lost_copy_is_not_checked_and_the_copy_step_fetches_it_again` | not checked; copy step verifies it again |
| pacing | `self_check::a_self_check_step_reads_no_more_than_its_bytes_budget_and_the_next_one_continues` | one copy per step with a 1-byte budget |
| AC-3 | `unrepairable::with_every_copy_bad_or_none_at_all_nothing_is_repaired_and_every_file_stays_as_it_is` | offered 0, damaged 1 refetched 0, every file byte-identical, marks kept, no audit row |
| AC-4 | `offers::an_offer_for_a_sound_file_or_from_an_unknown_data_server_is_not_eligible`, `offers::an_offer_that_fails_verification_is_rejected_and_changes_nothing`, `offers::of_two_data_servers_offering_the_same_file_only_the_first_repairs_it` | `NotEligible`, `Rejected`, one repair and one audit row from two concurrent steps, a late offer `NotEligible` |
| AC-5 | `away::damage_found_while_the_data_server_is_off_is_repaired_once_it_is_back` | `MainUnreachable`, paused, repaired after the pause; the wanted list still answers without the damaged file's holder |
| AC-6 | `in_motion::uploads_and_collected_files_are_not_repair_needs_and_offers_for_them_are_refused`, `in_motion::a_damaged_copy_of_a_file_being_collected_is_not_checked_reported_or_fetched` | only the committed marked file listed; uploading, retained and collected refused; collected copy not checked |
| AC-7 | `key::a_copy_under_a_key_not_held_waits_for_key_and_is_offered_only_after_the_key_arrives` | waiting 1, damaged 0, nothing fetched or offered; repaired after the key arrives |

Also fixed: `tests/copy/cursor.rs` compared the fetch order of two lanes (racy; sorted now).

## Points of the brief that did not hold

- The needs list has no stored length. The wanted list does not compute one from the record (it gives 0 for an absent file), 21 cannot compute 04's layout (no import of 04), and a damaged main file's length is not trustworthy. The data server offers its own copy's length, which 04 checks against the record.
- The self-check gets the stored length and holders of a damaged copy from the wanted list (`wanted(id - 1, 1)`), so the refetch uses the main server's length and only listed holders, with no new link call.
- `SelfCheckSummary` gained `refetched`, so "unrepairable" is countable (`damaged - refetched`).

## Notes for AZ-4516 (routes)

- Two data server routes: the needs page (`CopySource::needs_repair`, query `after`, `limit`) and the repair offer (`RepairIntake::offer`, body = stored bytes, length header). Map `NotEligible` to its own status and the link's `LinkError::NotEligible`. The offer body can be a whole file (up to the largest blob): it must stream and must not pass through the proxy's 100 MB limit in one piece, or the route needs ranged offers (not designed here).
- The intake serializes offers in-process; a slow data server holds other offers back for the duration of its body.

## Notes for AZ-4520 (status)

- `self_check_step` reports `damaged` and `refetched`; a damaged copy not repaired is logged `damaged copy not repaired` and found again each pass. `AlarmCode::DamagedCopy` should come from that difference; "waiting for key" stays a count.

## Notes for AZ-4521 (composition, run loop)

- Wire `MainRepairIntake::new(db, main stored port with unavailable marks, audit)` and `CopyEngine::repair_step` / `self_check_step` into `DataServerRun`. Type `CopySettings::check_budget` (default 512 MiB per step) and space the self-check steps so the bytes per second stay near 04's `scrub_max_rate`.
- The needs statement filters `unavailable_at IS NOT NULL` over `blobs` in id order with no index on the mark; with few marked rows it reads the table once per pass. Fine at the step interval; an index belongs to 04 if it ever matters.
- `_docs/02_document/system-flows.md` (scrub flow) still says automatic repair is not part of v1.0; not changed here (not in this task's doc list).
