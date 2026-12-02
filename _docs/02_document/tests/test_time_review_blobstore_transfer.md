# Review: 04_blobstore, 03_transfer and the blobstore/transfer pipeline_* binaries

Read-only review, 2026-12-02. Nothing was run. Seconds come from `run2_times.txt` (measured under load, so use them for ranking). All paths are under `src/` (`B` = `components/04_blobstore/tests`, `X` = `components/03_transfer/tests/transfer`, `S` = `server/tests`).

## Per-binary table

| Binary | Tests | Seconds | Verdict |
|---|---|---|---|
| blobstore::barrier | 23 | 2.6 | 5 `release.rs` tests are crate-graph/source-text checks (remove). Rest is fake-hook unit logic: keep. |
| blobstore::blob_logs | 1 | 24.9 | log contract (unsure, owner call); 64 MiB named by AC-5 text |
| blobstore::blobstore | 30 | 9.1 | 5 schema-shape tests (remove); rls 4 -> 1 merge; config/errors keep |
| blobstore::format | 48 | 0.6 | keep, 2 trivial (zeroize, constants) |
| blobstore::gc_sweeper | 17 | 21.8 | keep (core GC logic) |
| blobstore::gc_sweeper_logs | 1 | 1.2 | log contract (unsure) |
| blobstore::keyring | 28 | 30.0 | wrap 6 -> 1 merge; rest keep |
| blobstore::keyring_logs | 1 | 1.1 | log contract (unsure) |
| blobstore::log_events | 3 | 0.0 | source-text scan of `src/` (remove) |
| blobstore::maintenance | 35 | 50.6 | health 4 -> 1 merge; rest keep (epoch_kill unsure) |
| blobstore::maintenance_logs | 1 | 1.2 | log contract (unsure) |
| blobstore::metrics | 5 | 2.5 | keep |
| blobstore::orphan_sweeper | 17 | 78.9 | modes 5 -> 1 merge; names/partial possible merges; slow because every test builds a Scene |
| blobstore::orphan_sweeper_logs | 1 | 11.7 | log contract (unsure); repeats `modes` numbers |
| blobstore::reader | 20 | 31.6 | keep (tamper is the reference for the 8 damage cases) |
| blobstore::reader_gib | 1 (release only) | n/a | memory bound AC-7, perf class (unsure) |
| blobstore::rows | 27 | 15.8 | keep |
| blobstore::scrub | 15 | 97.5 | 1 removal (`rate`); termination and races demanded by AC text |
| blobstore::scrub_logs | 1 | 1.4 | log contract (unsure) |
| blobstore::security | 20 | 95.6 | 7 removals (duplicates of reader/keyring/migration tests), 1 round reduction |
| blobstore::writer | 31 | 44.7 | plan 4 -> 1 merge; rest keep |
| blobstore::writer_floor | 1 | 0.2 | keep |
| blobstore (lib unit) | 16 | 0.1 | keep |
| transfer::transfer | 194 | 435.9 | 1 dup, 5 shape, 2 self-table; merges in start_refusals, start_shortcut, rls; durations mostly AC-demanded |
| transfer::volume_floor | 2 | 6.9 | keep |
| transfer::progress_memory | 1 | 0.0 | keep (cheap sizing bound) |
| transfer::download_memory | 1 (ignored) | n/a | never run, 5 GiB, perf class (remove) |
| transfer::range_memory | 1 (ignored, nightly) | n/a | ST-03-3 range-abuse memory; unsure |
| transfer (lib unit) | 48 | 0.3 | keep |
| server::pipeline_large_upload_cleanup | 4 | 225.0 | 3 removals (real 1-minute TTL waits), 1 unsure |
| server::pipeline_small_batch | 6 | 145.6 | 5 removals, 1 unsure |
| server::pipeline_scrub | 7 | 72.4 | 5 removals, 2 unsure |
| server::pipeline_large_upload | 4 | 43.8 | 3 removals, 1 unsure |
| server::pipeline_large_upload_account | 3 | 5.2 | 3 removals |
| server::pipeline_download | 4 (+1 ignored) | 6.9 | 4 removals |
| server::pipeline_gc_retention | 6 (feature `test-clock`, not in run2) | n/a | 2 removals, 4 unsure |

Fixed cost per DB test: about 0.4 to 1.3 s in `rows`, `keyring`, `gc_sweeper`, `blobstore`, `transfer`; about 4 s per orphan_sweeper test (Scene/Rig build). The pipelines start the real binary and wait for real one-minute TTLs (the minimum the key table accepts), so their time is wall clock, not load inflation.

## 1. Duplicate coverage (removal candidates, need owner approval)

The ids in doc comments: AC numbers are those of the task specs in `_docs/02_tasks/done/`.

### 1a. Pipelines (real server binary) against component tests

| Proposed removal (file:line, seconds) | Already proves it (file:line) | Anything left unproved if removed |
|---|---|---|
| `S/pipeline_large_upload_cleanup.rs:30` ac5 scheduled reaper removes idle session (87.6 s) | `X/reaper.rs:82` acked upload never committed leaves nothing after TTL (reserved 0, 0 revisions, 0 sessions, 0 blob rows, file gone); `X/reaper.rs:18` exact release once; interval registration: `server/tests/composition_scheduling.rs` `janitors_run_on_their_owners_configured_intervals` (session_reaper, orphan_sweeper, receipt_janitor, gc_sweeper, scrub_janitor each at its config interval) | Only that the scheduler thread really ticks in a running binary |
| `S/pipeline_large_upload_cleanup.rs:57` ac6 scheduled orphan sweep (13.4 s) | `B/orphan_sweeper/age.rs:14` old rowless file removed only after the age, uploading file kept; `B/orphan_sweeper_logs/main.rs` WARN "orphan blob file" | Registration (covered by composition_scheduling) |
| `S/pipeline_large_upload_cleanup.rs:146` ac68 SIGKILL before commit (62.1 s) | `X/reaper.rs:82` (same end state), `X/crash_cases.rs` `a_large_upload_dropped_before_commit_publishes_nothing_and_commits_after_the_restart` (6.0 s), `B/orphan_sweeper/age.rs:14` | The real process kill. The outcome tested is the same cleanup end state |
| `S/pipeline_small_batch.rs:49` ac1 200 staged files, one feed advance (10.2 s) | `X/batch_commit.rs:12` 500 entries, `distinct_seqs == 1` ("one stamp for the batch"), reserved/usage released | HTTP/2 staging and the HTTP feed listing |
| `S/pipeline_small_batch.rs:89` ac2 replayed commit id (0.7 s) | `X/batch_replay.rs:15` identical resend returns the stored response, applies nothing | none (wire JSON equality) |
| `S/pipeline_small_batch.rs:120` ac3 invalid name and expired staged key fail alone (60.7 s, real 1-min wait) | `X/batch_commit.rs:12` (`InvalidName` at 7, `ParentGone` at 300, 498 committed), `X/real_plan.rs:143` staged row gone before publish fails alone as `UploadNotFound`, `X/reaper_race.rs` staged file gone is `UploadNotFound` | the mapping `upload_session_gone` on the wire (11_http_api tests: `datapath/commits.rs`) |
| `S/pipeline_small_batch.rs:199` ac5 scheduled reaper removes expired staged file (61.5 s) | `X/reaper.rs:18` (20 expired staged rows reaped, reservation released once, rows gone before files) | none beyond scheduler tick |
| `S/pipeline_small_batch.rs:222` ac6 scheduled receipt janitor (11.7 s) | `X/receipt_janitor.rs:25` only receipts older than the TTL are deleted (100 aged receipts, AZ-3756 AC-3) | none beyond scheduler tick |
| `S/pipeline_large_upload.rs:79` ac2 resume after dropped connection (20.9 s) | `X/resume.rs:117` `get_upload_after_a_drop_needs_only_the_cut_in_flight_blocks` (25.1 s, 100 MiB over 4 lanes, AZ-3736 AC-1) | none (HTTP cut of a body) |
| `S/pipeline_large_upload.rs:111` ac3 typed refusals (2.4 s) | `X/start_refusals.rs:21..` (quota, bad name), `X/put_verify.rs:53` (hash mismatch), `X/commit_upload.rs` `commit_upload_with_a_block_missing_needs_that_block`; status codes 507/422/409 in `components/11_http_api/tests/it/datapath/uploads.rs`, `commits.rs`, `errors/cases.rs` | none |
| `S/pipeline_large_upload.rs:153` ac6 abort leaves nothing (1.8 s) | `X/abort.rs:14` releases exactly its reservation once; `X/abort.rs` `abort_upload_after_a_restart...` | none |
| `S/pipeline_large_upload_account.rs:23` (1.7 s), `:76` (1.1 s), `:114` (2.5 s) | `X/real_guard.rs:16` real 01 guard refuses every entry point with nothing written; `X/start_open.rs:186` deleting account reserves nothing; `X/stamp_order.rs:65` and `X/real_plan.rs:49` blob and media effects run before the stamp | none |
| `S/pipeline_download.rs:122` ac2 inline/attachment (1.6 s) | `X/security_content.rs:56` hostile files attachment, positives inline whatever the name; `components/03_transfer/src/serving.rs` unit `disposition_is_inline_for_the_seven_allowlisted_types_only`; headers: `11_http_api` `content/headers.rs` (named in gap-decisions as the surviving coverage) | none |
| `S/pipeline_download.rs:160` ac3 flipped byte cuts the stream (2.1 s) | `X/download_failures.rs:37` corrupt chunk ends full body with error, a range before it reads; `B/reader/findings.rs` first corrupt read marks the blob once; `B/blob_logs/main.rs:87` ids-only log line | none |
| `S/pipeline_download.rs:208` ac5 (1.7 s), `:247` ac6 (1.5 s) | `X/download_access.rs:31` older revision only with retained_ok; `X/download_access.rs` folders/gone/foreign are not found; HEAD/route in `11_http_api` | HEAD without body (HTTP layer) |
| `S/pipeline_scrub.rs:183` ac2 scheduled metrics, health degraded (6.9 s) | `B/scrub/termination.rs:15` asserts the four `sunnycloud_scrub_*` series and the unavailable marks; `B/maintenance/health.rs:29` contributor Degraded with 5 marked rows | none |
| `S/pipeline_scrub.rs:224` ac3 one summary per run, integer counts (8.8 s) | `B/scrub/termination.rs:15` (exactly one `scrub_summary`, counts 300/3/2) and `B/scrub/cycle.rs` | none |
| `S/pipeline_scrub.rs:272` ac4 pause while downloads hold the gauge (28.8 s) | `B/scrub/pause.rs:17` step reads nothing above the limit, resumes; `pause.rs` open download and in-flight write each count in the gauge | wiring of the reader into the gauge (the pipeline proves it end to end) |
| `S/pipeline_scrub.rs:321` ac80 full scrub beside uploads and GC (11.8 s) | `B/scrub/races.rs` 5 targeted race tests plus `:260` 200 random races (AZ-3745 AC-80) | none |
| `S/pipeline_scrub.rs:441` ac5 source-text check `missing_callers` (0.01 s) | none needed: it greps the text of the calling files | n/a (category 3 too) |
| `S/pipeline_gc_retention.rs:86` ac1 scheduler collects after day 7 (not in run2) | `B/gc_sweeper/backlog.rs:15` nothing before due time, all at it; `B/rows/schedule.rs:25` due = now + 7 days | CLI/scheduler wiring |
| `S/pipeline_gc_retention.rs:300` ac5 crash after the unlink (not in run2) | `B/gc_sweeper/crash.rs:21` batch dies after the file step, finished by the cycle after the lease | the real SIGKILL |

### 1b. Component against component

| Proposed removal | Already proves it | Extra assertions lost |
|---|---|---|
| `B/security/attacks.rs:120` each_damage_case (5.2 s; ST-04-3, AC-6) | `B/reader/tamper.rs:186` same 8 damage cases (`damages()` is a copy), stricter: exact verified byte count, per-chunk ranges, no bytes after error | none (tamper asserts `bytes.len() == first*CHUNK`, attacks only `<=`) |
| `B/security/attacks.rs:212` wrapped key of one blob for another (2.7 s) | `B/reader/tamper.rs:327` same open, `KeyUnavailable`, plus `B/keyring/wrap.rs` `a_wrap_of_one_blob_does_not_unwrap_as_another` | none |
| `B/security/attacks.rs:151` rolled-back file (4.0 s) | damage case (b), "truncated at a chunk boundary", in `tamper.rs:186` (a snapshot after block 0 is a file cut at a chunk boundary with the non-final flag) | the snapshot is taken through the real writer, not by `set_len` (same reader path). Medium confidence |
| `B/security/accounts.rs:89` b gets no reference (1.4 s) | `B/rows/catalog.rs` `own_blob_returns_its_ref_and_foreign_or_unknown_ids_return_none`; `B/rows/pending.rs` `counts_exactly_the_queued_unremoved_blobs_of_the_account`; `B/reader/tamper.rs:327` (forged ref opens nothing) | none |
| `B/security/accounts.rs:174` runtime role cannot ALTER/DROP/TRUNCATE/INDEX (1.3 s) | `B/blobstore/migration.rs:171` (DML works; ALTER ADD/DROP COLUMN, DROP TABLE, DISABLE RLS refused with 42501) | `TRUNCATE blob_gc` and `CREATE INDEX` are only here: add those two statements to the migration.rs list when removing |
| `B/security/keys.rs:55` another master key refuses the start (3.8 s) | `B/keyring/start.rs:244` `a_different_master_key_leaves_no_keyring_so_no_blob_can_be_opened` (mismatch, operator text, unwrap `KeyUnavailable`); `keyring/wrap.rs` never-verified keyring unwraps nothing | reading through the reader (reader maps unwrap failure to `KeyUnavailable`: `reader/findings.rs:133`) |
| `B/security/keys.rs:130` ring lacks the blob's key id (2.7 s) | `B/reader/findings.rs:133` (open and read_head `KeyUnavailable`); `B/keyring/wrap.rs` `a_key_id_the_ring_does_not_hold_is_key_unavailable`; `B/keyring/rotation.rs` ring tests | none |
| `B/scrub/rate.rs:34` measured rate within 10% (9.2 s, wall clock) | `src/scrub/pace.rs` unit tests (`consecutive_charges_are_spaced_by_bytes_over_rate`, `bytes_charged_over_a_window_never_exceed_the_rate`, deterministic, ManualClock) | proof that the scrubber calls the pacer; the measured rate is a perf budget (NFT-RES-LIM-05, waived 2026-12-02) |
| `X/security_protocol.rs:51` put_block abuse (2.0 s; ST-03-2) | `X/put_verify.rs:53` hash mismatch, `:86` wrong lengths, `:129` index out of range, `:155` other bytes conflict; `X/start_refusals.rs` zero/too-large start | "chunked, no length" case (declared length 0 -> `LengthMismatch`): check `put_verify.rs:86` covers it before removal |

## 2. Table-driven merges (allowed without approval; every assertion kept)

| Group | File:lines | Tests -> 1 | DB clones saved |
|---|---|---|---|
| keyring wrap/unwrap | `B/keyring/wrap.rs:16-149` (6 tests, one loaded keyring each) | 6 -> 1 (5 tests saved) | 5 |
| orphan sweeper modes: delete, report, off, second delete run, kept whatever the row state | `B/orphan_sweeper/modes.rs:9-113` (5 tests, 4 build the same 130-file Volume) | 5 -> 1 (4 saved; run off, report, delete, delete again on one volume) | 4 clones + 3 Volume builds (about 14 s of the 21.5 s) |
| blobstore rls reads and write refusal | `B/blobstore/rls.rs:50-157` (4 tests, same `two_accounts()` + one scoped query) | 4 -> 1 (3 saved) | 3 |
| transfer rls reads and write refusal | `X/rls.rs:50-171` (4 tests, same shape) | 4 -> 1 (3 saved) | 3 |
| start refusals (every refusal leaves the footprint unchanged) | `X/start_refusals.rs:21-250` (11 tests; ceiling, quota, 9th session, floor, slash, missing/file/deleted/foreign parent, zero byte, 100 refused starts) | 11 -> 1 (10 saved; the 9th-session case last) | 10 |
| start shortcut (`NothingToSend` vs start a session) | `X/start_shortcut.rs:25-` (11 tests; groups: nothing-to-send 5, starts-a-session 4, TTL/clock 2) | 11 -> 3 (8 saved) | 8 |
| blob health probes | `B/maintenance/health.rs:29-141` (4 tests, same Rig + `health()`) | 4 -> 1 (3 saved) | 3 |
| writer plan | `B/writer/plan.rs:9-73` (4 tests; plan is pure, each pays a Rig) | 4 -> 1 (3 saved) | 3 |

Merge totals: 39 tests saved, about 44 s (load-inflated, DB clones at 0.5 to 1.3 s and Scene builds at 4 s).

Possible further merges, not counted (arrange differs, needs a design look): `B/orphan_sweeper/names.rs` 4 -> 1 (25 s), `partial.rs` 4 -> 1 (7 s), `X/stage_refusals.rs` 7, `X/start_open.rs` 10, `X/stage_small.rs` 6, `X/put_verify.rs` 6, `X/vault_size.rs` 4, `X/download_ranges.rs` 5, `X/abort.rs` 5.

## 3. Tests that do not test our business logic (removal candidates, need approval)

| Test | Reason |
|---|---|
| `B/barrier/release.rs:25,34,43,62,81` (5 tests, 1.36 s; AC-5) | read `Cargo.toml` text, run `cargo tree`, `grep -rl` over the workspace, and read `lib.rs` text: crate graph and source text. The surviving gate is the CI release check |
| `B/log_events/main.rs:~190,~210,~235` (3 tests) | parse the source text of `src/` for `log_*!(` calls and `println!`; shape of source text |
| `S/pipeline_scrub.rs:441` ac5 | `missing_callers` greps the text of calling files |
| `B/blobstore/migration.rs:38,66,89,247` (4 tests, 2.9 s) and `B/blobstore/rls.rs:159` (0.7 s) | Postgres catalog shape (column lists, index definitions, policy text equals the identities table, up/down/up grants). The behaviour tests next to them (`migration.rs:120` constraints, `rls.rs` isolation, `migration.rs:171` DML/no DDL) stay |
| `X/migration.rs:36,68,92`, `X/access.rs:142`, `X/rls.rs:173` (5 tests, 4.1 s) | same reason for the transfer tables |
| `B/format/data_key.rs:33` | tests the `zeroize` crate and a trait bound (`ZeroizeOnDrop`) |
| `B/format/layout.rs:14` | constants equal their literals |
| `B/barrier/real_sync.rs:12,27` | `fdatasync` on a regular file succeeds / on `/dev/null` fails: the OS. Our error mapping is proved by `barrier/failure.rs` with the hook |
| `X/errors.rs:81` | tests its own expected-table (21 entries, unique wires) |
| `X/errors.rs:173` | parses `contracts/03_transfer/client_protocol.md` and compares with code: shape of a document |
| `B/security/stolen_disk.rs:162` | `#[ignore]` NOT-RUN(C-priv): needs a loop-mounted XFS image; filesystem/infra |
| `components/03_transfer/tests/download_memory.rs:104` (+ helper `tests/perf/load.rs`, 318 lines) | `#[ignore]`, 5 GiB, about an hour in debug, never gave a PASS; it is PT-03-5, performance budget class waived in Round 4 |

Partly OS: `B/maintenance/health.rs:~85` (`free_bytes_follow_the_filesystem...`) compares `free_bytes` with `statvfs` with a 16 MiB tolerance; the `below_floor` decision is ours, the byte reading is the OS. Kept inside the health merge.

## 4. Other over-testing

| Test | Finding | AC text |
|---|---|---|
| `B/security/rewrite.rs:198` two concurrent writers, 8 rounds (24.8 s) | 3 rounds prove the same invariant | AC-10 of AZ-3747 names no count. Saves about 15 s |
| `X/real_plan.rs:202` reaper vs commit, 100 rounds with real media job (13.5 s) | the one-winner invariant is proved by `X/reaper_race.rs:43` (500 rounds, AZ-3756 AC-2); keep the media-job assertion at 20 rounds | `tree_commit.md:79` names the row without a count. Saves about 10 s |
| `B/scrub/races.rs:260` 200 random races (10.7 s) | would be cut, but AZ-3745 AC-80 says "200 randomised-timing iterations" | demanded: keep |
| `B/scrub/termination.rs:15` 300 blobs of 1 MiB (62.3 s) | heavy | AZ-3745 blackbox table says "300 blobs, writer every 20 ms": demanded, keep |
| `B/blob_logs/main.rs:87` 64 MiB vs 2 MiB (24.9 s) | AZ-3748 AC-5 says "64 MiB and 2 MiB": demanded, keep |
| `X/erase.rs` (19 s), `X/resume.rs` x2 (25 s each), `X/put_lanes.rs` (21.5 s), `X/batch_commit.rs:12` and `batch_replay.rs` 500 files (18.6 s each) | counts come from the AC text (AZ-3757 AC-1: 30 sessions, 200 staged, 5,000 receipts; AZ-3736 AC-1: 100 MiB over 4 lanes; AZ-3754: 500 entries) | demanded: keep |

## Unsure (not counted)

- `B/security/attacks.rs:194` whole file moved to another blob id (2.8 s): close to damage case (f) of tamper plus `format/binding.rs` "opened as another blob is corrupt", but the whole-file copy path is not literally identical.
- `B/security/accounts.rs:136` sweepers reach every account (scrub and GC over two accounts): `gc_sweeper` and `scrub` tests use one account; keep one multi-account test.
- `B/security/keys.rs:80` key B loaded as key id 1 (3.8 s): no unit test unwraps under a different loaded key.
- `S/pipeline_large_upload_cleanup.rs:160` ac68 SIGKILL during the commit (62.0 s): only test that kills a process mid-commit, but its assertion is "either a whole revision or a cleaned-up upload" (non-deterministic); atomicity is Postgres's. Likely removal if the owner agrees.
- `S/pipeline_large_upload.rs:29` ac1 64 MiB over h2 with long-poll wake (18.6 s): only whole-path smoke; the long-poll part is another component's.
- `S/pipeline_scrub.rs:62` ac1 and `:117` ac2 (CLI exit codes, status, health, 11.9 s + 4.2 s): CLI is outside the component tests.
- `S/pipeline_small_batch.rs:169` ac4 (0.8 s): zero-byte commit through the staged path: not directly in a component test (only `stage_small` zero byte).
- `S/pipeline_gc_retention.rs:113` gc-run CLI, `:148` derived blobs, `:200` restore, `:267` horizon: cross-component (CLI, tree, derived).
- The 6 `*_logs` binaries and `blob_logs` (7 tests, 41.5 s): check our own log lines (AZ-3748). Product observability, not infrastructure; owner's call.
- `B/maintenance/epoch_kill.rs:39` (kills a child process mid-write): tests our tmp+rename atomicity with a real kill.
- `B/reader_gib/main.rs` (1 GiB, release only) and `components/03_transfer/tests/range_memory.rs:347` (1 GiB, nightly): memory bounds, perf class; range_memory also carries ST-03-3.
- `X/security_dos.rs:129` concurrent starts stop at cap and quota (3.9 s): overlaps `X/start_open.rs` `sixteen_concurrent_starts_against_a_cap_of_eight_open_exactly_eight`; the quota part is not covered there.
- `X/download_access.rs` `only_the_seven_allowlisted_sniffed_types_are_inline` and `download_ranges.rs` `a_range_past_the_end_is_not_satisfiable`: through-service twins of unit tests in `src/serving.rs` and `src/sniff.rs`, but they run on real blob bytes.

## Totals

- Removal candidates (need owner approval): **60 tests**.
  - 25 pipeline tests (23 measured, 2 in `pipeline_gc_retention`, which needs `test-clock` and is not in run2): about **401 s**, mostly wall-clock waits.
  - 26 blobstore component tests: about 35 s (of these 5 + 3 + 2 + 2 + 5 category-3 tests are near zero seconds).
  - 9 transfer tests: about 6 s.
- Merges (allowed without approval): **39 tests saved** (8 groups, 49 tests -> 10), about **44 s**.
- Round reductions (section 4): about **25 s**.
- Estimated seconds saved: about **510 s** summed over tests under load (about 443 s from removals, 44 s from merges, 25 s from reductions). Suite-level gain depends on parallelism; the one-minute pipeline tests (priority 90 in `nextest.toml`) set the end of the run today.
- Worth noting: the pipeline binaries are 5 of the 6 slowest groups and each duplicates a component test (section 1a).
