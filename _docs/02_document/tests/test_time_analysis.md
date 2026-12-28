# Test time analysis (AZ-4466, 2026-12-02)

Question of the owner: the full workspace run (`cargo nextest run --locked --no-fail-fast --workspace`) takes about
10.5 minutes for 4,578 tests. (1) Do we need that many tests? (2) Timer waits should be stub time. Target: about 3 minutes
without weakening any assertion.

## Answer in short

1. **The run was slow because of the test harness, not because of the number of tests.** Two harness defects cost about
   half of the time: every database test waited up to 10 s for connections the test itself still held, and every test
   ended with `DROP DATABASE`, which makes Postgres run an immediate checkpoint with `fsync` (about a second each, 1,700
   times). Both are fixed (below). Wall time went from **671.8 s to 223 s (best run, host load about 20) and 265 s (final run, host load 19 rising to 32)**. The
   summed per-test time went from **7,870 s to 4,235 s and 5,090 s** (it rises with host load). The CPU the run needs is
   about 2,900 CPU-seconds (2,245 s in the test processes, 634 s in Postgres): about 2 minutes on 24 free cores plus the
   45 to 50 s of tests that must run alone, so about 3 minutes on a quiet host. The host is shared (another user's
   `clippy-driver` builds ran during every run), so I could not measure a quiet one.
2. **We do not need that many tests.** About 850 of the 4,578 (19%) are removal or merge candidates, with evidence
   (file:line of the test that already proves the same thing). 624 are removal candidates and need the owner's approval;
   228 are merges of cases of one behaviour into table-driven tests, which keep every assertion and need no approval.
   Removing and merging them saves about 1,100 s of summed test time but **only a part of that in wall time**: the run
   is now limited by 44 s of tests that must run alone, and by the CPU of the host, not by the number of tests. Details
   and the list are in "Question 1".
3. **Timer waits.** Component tests already run on a stub clock (`sc_testdb::clock_at_start`, `ManualClock`). The real
   waits that remain are in the tests that start the real server binary (the upload and staged-file TTL has a one-minute
   minimum, so six tests wait 60 s of real time) and in three single tests. The product's test clock exists only in a
   `test-clock` build, which the default workspace run does not build. Section "Question 2" says what can use it, what
   cannot, and what the owner has to decide.

## Applied on 2026-12-03

The owner approved the merges and then the removals of "Question 1". Both are done; the text below this section describes
the suite as it was before them.

| | Before (4,578 tests) | After (3,743 tests) |
|---|---:|---:|
| Full workspace run, wall | 223 to 265 s | 172.5 s and 176.8 s |
| Summed per-test time (final run) | 5,090 s | 3,366 s |
| Host load during the final run | 19 to 32 | 17 to 31 |

* 835 tests fewer: 616 removed, 219 saved by merging cases into table-driven tests (every assertion kept as a labelled row).
* Not removed although listed: one `h2_settings` test (IT-11-18), one `api_services` and one `composition_root` test (CI
  names the binaries), four decoder `marker::tests` (removal leaves dead code in the container test crate). One media
  merge (hostile outputs) was not possible without changing what a case proves.
* Not done, because not approved: iteration and round cuts, everything on the "unsure" lists.
* Verified on the result: `scripts/ci/rust-lint.sh` (all feature builds), both IT-case suites (`check-it-suite.sh`, 20 of 20
  and 19 of 19), the CI feature-flag test commands (`--features vault`, `--features test-clock`, `test_hold`; run before
  the last removal of unused helpers, which lint covers), `check-db-gates.sh`. Docker suites were not run.
* Waivers: `gap-decisions.md` Round 5. The dependency layering rules of the removed crate-graph scans are back as
  cargo-deny bans (`scripts/ci/layering.py`, in the `supply-chain` job); Round 5 lists what a ban cannot express.
* Some component test documents still name removed tests or files; the waivers are the record.

## Measured again on 2026-12-28

The run had grown to 5,004 tests and 400 to 800 s. Two full runs on rig under the same conditions: 18 tests at once, no core limit of our own,
through `scripts/dev/rig-run.sh`, the test database on disk (port 57432), before and after the fixes below.

| | Before | After |
|---|---:|---:|
| Wall | 485.4 s | 347.2 s |
| Summed test time | 7,497 s | 5,053 s |
| Processor time of the tests (user + system) | 2,642 s | 1,386 s |
| Result | 3 failed (2 on a disk stall, 1 on a 50 ms limit) | all 5,004 passed |
| Cores the power guard allowed, median (least to most) | 14 (1 to 16) | 5 (1 to 16) |

The second run had far fewer cores, because another job kept a processor hot, so the gain on a quiet host is larger than the table shows.
It was not measured. The runs of early December (172.5 s for 3,743 tests) had no power guard.

**What the tests waited for, and what was done**

| Cause | Size | Done |
|---|---|---|
| The block store's tests ran unoptimised cipher code: generic code is compiled in the crate that uses it, so `opt-level = 3` on the cipher crates did not reach it | scrub test 262 s of processor time, now 4; resume tests 45 s, now 3 | `sunnycloud-blobstore.opt-level = 2`; `vault-core` from 1 to 2 (its 28 slowest tests 12.7 s, now 3.6 s). Building the store after an edit: 4.1 s instead of 3.3 s |
| Every test process repeated the setup of the database server under one lock | 1,058 connection-seconds of waiting | The setup is skipped when it is found done; databases are cloned side by side (`src/shared/testdb/src/cluster.rs`) |
| A login hashed its password 4,096 times, unoptimised: 30 ms, about six logins per database test | the smallest database test 0.31 s, now 0.13 s | `scram_iterations = 1` on the test server |
| The disk: the many database copies wrote 43 GB, and the SSD falls to about 47 MB/s when it is busy for long | seconds 340 to 430 of the first run | Less waiting before it; the second run had no such stall. A database in memory avoids it (`_docs/gotchas/developing-on-rig.md`) |
| The listing test published 10,000 files with a plan made on empty tables | 61 s alone, now 42 s | `ANALYZE` after every batch |
| The hashing tests of `sync-core` made their 400 MiB byte by byte, unoptimised | 18 s, now 1.5 s | Whole periods are copied, the bytes are the same. Done after the second run, so not in its numbers |
| Three tests failed on a busy host only | the 50 ms limit of the vault's memory check; the 200 ms rhythm of the decoder's alive events; a 10 s hang guard in the realtime tests | The first two run alone; the guard is 60 s (no assertion measures it) |

**What stays, and why**

* 28 tests run alone, one after another: about 49 s at the start (27 and 47 s in the second run). Each measures a time limit or fills a volume.
* The power guard of rig (400 W for the whole server) and the heat of its processors decide the number of cores, until the server moves.
* Tests that are long because of their rounds or data size: 79 tests over 10 s make 2,722 s of the 5,053 s. The longest,
  `publish_concurrency`, ran from second 47 to 325, so it alone set the length of the run. The owner decided that 13 of them run short
  every day and at full size every night (next section).
* Deleting old file versions is slow in the product itself, a missing index: queue item `revision-delete-missing-index`.

**The same day, with 13 long tests in a short version** (owner decision D89; sizes and what each loses:
`_docs/02_task_plans/rust-full-test-run-time/long_tests.md`)

| | Before | After |
|---|---:|---:|
| Wall | 347.2 s | 251.6 s |
| Summed test time | 5,053 s | 3,326 s |
| Processor time of the tests (user + system) | 1,386 s | 1,107 s |
| Result | all 5,004 passed | all 5,003 passed (one clip runs only at night) |
| Cores the power guard allowed, median | 5 | 7 |

The second run also had more cores, so not all of the gain comes from the shorter tests. The first 52 s are the tests that run alone, and
in the last 24 s one test ran by itself (`ten_thousand_seeded_passphrases_...`); it now starts before the others. A third run with that change,
on a quiet host with a median of 10 cores: **212.1 s**, all 5,003 passed. The 13 tests at full size take 132 s on rig with nothing else
running (`scripts/ci/full-size-tests.sh`).

## What was measured and changed

### Where the time went (baseline: 671.8 s wall, 7,870 s summed test time, load average 20, other users on the host)

* The average test cost 1.7 s, a test alone costs 0.2 to 0.4 s (for example `tree keys::tombstoned_child_does_not_block_a_new_live_one`:
  0.28 s alone, 2.8 s inside the full run). The difference was queueing, not work.
* **A test holding a pool clone waited 10 s.** `TestDb::finish` polled `pg_stat_activity` up to 200 times at 50 ms for the
  connections of the dropped pool to close. Harnesses that keep a component object alive (every `07a_quota` test: the
  `PgQuotaAdmin` holds a pool clone) never reach zero, so each paid the whole 10 s, and the result is ignored by those
  tests. Alone, `rolled_back_initialize_leaves_no_row` took 13.8 s. Fix: the wait ends when the count has not fallen for
  1 s (a closing pool closes in milliseconds); tests that assert `finish() == 0` still get the exact count.
* **`DROP DATABASE` forces a checkpoint.** The dev Postgres counters before the baseline: 8,840 requested checkpoints
  against 1,290 timed, 8,300 s of summed sync time, about 0.9 s of `fsync` per checkpoint. A test that ended waited for
  the next checkpoint, and every clone (9 MB through the WAL) adds files to flush. Fix: `sc_testdb` switches the test
  server to `fsync = off` and `full_page_writes = off` once (`ALTER SYSTEM` and a reload, under the setup lock). The
  server behind `DATABASE_URL` is already a throwaway test server (the harness creates roles on it and drops databases
  by name). In CI the Postgres is a service container whose flags cannot be set from the workflow, which is why the
  switch lives in the harness. **`synchronous_commit` must stay on**: with it off, hint bits wait for the commit record
  to be flushed, so the `VACUUM (ANALYZE)` right after the bulk insert cannot mark pages all-visible and
  `media-api plans::the_per_account_queued_count_uses_the_queued_index` sees a sequential scan (found and fixed).
* Measured on single crates (same host, load 6 to 16): quota 36.0 s to 10.6 s (summed test time 553 s to 100 s), tree
  112 s to 74 s (734 s to 377 s; the rest is its 70 s test). A throwaway container with `fsync`, `full_page_writes`
  and `synchronous_commit` all off ran the tree crate in 62 s (sum 324 s) at the same time of day.
* **Not the cause** (measured, so the lock stays): the global advisory lock around `CREATE DATABASE` (removing it left the
  transfer crate at 35.7 s against 34.9 s), the number of connections, Postgres `shared_buffers`. Per DB test the test
  process uses 0.1 s CPU and Postgres 0.18 s CPU, so 1,700 DB tests are about 500 CPU-seconds, not the bottleneck.

### Scheduling (`src/.config/nextest.toml`)

* Nextest starts tests in binary order, so a 60 s test that started late stretched the end. Three `priority` overrides now
  start (100) the tests that run alone first, (90) the tests that cannot end before a minute and the 100-round races, and
  (50) the other tests above about 12 s.
* Tests that need the whole host (`threads-required = "num-test-threads"`: the two free-space floor tests, `image_bounds`,
  `probe_bounds`, the container binary, and seven wall-clock budget tests) are a barrier. Together they take 44 s, run one
  after the other at the start of the run, and are now the floor of the wall time: the 24 slots are idle meanwhile.
  They are the owner's decision ("product wall-clock limits stay and run alone") and are untouched; the biggest are
  `purger::budget::it_07_11` 11.4 s (a 5,000-file purge), `probe_bounds` 8.2 s, `race_move_edit` 5.1 s (its 60 s bound
  stays).
* After the first 44 s the 24 slots stay busy (timeline from the junit file: 24.0 busy slots from second 50 to 210) and
  the host runs at load average 20 to 25 because other users build there (`clippy-driver` of another user was running
  during the final runs), so the wall time of the middle part is set by CPU, and a quiet host is faster.
* Wall time cannot go below the slowest chain. After the fixes the longest single tests are the six real one-minute
  waits (60 to 90 s), `fifty_concurrent_commits...` (38 s alone on a quiet host, 114 s in the full run), the scrub
  termination test (62 s, 300 blobs of 1 MiB with fsync), and `last_admin_races` (43 s, 100 rounds of two 200 ms
  holds). All start in the first minute now, so none is last.
* CI: the six rust-test shards use `--partition count:N/6`, so they get the same priorities and the same harness fix, and
  each shard has its own Postgres service container. Shard balance changes with the new times (I did not measure per shard); I did not touch `.github/workflows/ci.yml`. If a shard is now much shorter than the others, the
  partition count can be lowered (owner decision).

### Test-support fixes found on the way (flakes under the faster run)

* `server/tests/serve_support`: ports were probed with `bind(0)`, so a port free at the probe could become the source port
  of another test's outgoing connection before `serve` bound it (seen once: "cannot bind the internal listener"). Ports
  are now probed below the ephemeral range (20000 to 31999) starting at a block derived from the pid.
* `Pipeline::finish` (the stop at the end of a pipeline test) had a 10 s hang guard, but the process finishes the janitor
  cycle it is in (27 s for an orphan-sweep cycle on the loaded host). The guard is 90 s. Nothing measures this time; the
  shutdown tests assert their own bounds in their own files.
* One known load-sensitive failure remains outside the scope: `decoder-runner probe_bounds ...is_fast...` compares a
  relative timing and failed once in the baseline at load average 20 (its own comment says a loaded host skews it).

## Changed tests and why each still proves the same thing

No test body was changed, no assertion was touched, no test was deleted or merged. The changes are in shared test support:

| Change | File | Why the tests mean the same |
|---|---|---|
| `finish` stops waiting when the connection count stops falling | `src/shared/testdb/src/cluster.rs`, `lib.rs` | The returned count is the same number as before for a pool that closes (the count reaches 0 and the function returns at once). A pool that is still held returns its count after 1 s instead of 10 s; every test that asserts the count (59 direct `assert_eq!(db.finish().await, 0, ...)` sites and the harness wrappers of identity, blobstore, tree, transfer, sharing, media, vault, feed) still asserts it, and `testdb/tests/test_db.rs::finish_reports_zero_connections_once_the_pools_are_dropped` still checks the zero case. |
| Test server runs with `fsync` and `full_page_writes` off | `cluster.rs` `relax_durability` | Durability across a server crash is not asserted anywhere in the workspace (no test kills Postgres). Query results, plans, locks and constraints do not depend on it. `synchronous_commit` stays on because the plan tests do depend on it. |
| Nextest priorities | `src/.config/nextest.toml` | Only the start order changes. |
| Port probing, 90 s stop guard | `server/tests/serve_support/mod.rs`, `pipeline_support/mod.rs` | The ports are still four free loopback ports per server; the guard only stops a hung process. |

## Question 1: do we need 4,578 tests?

### Where they are

Tests per crate (final run; seconds are the summed per-test times of one full run on a loaded host, so they overstate
the work, use them for ranking):

| Crate | Tests | Summed s |
|---|---:|---:|
| sunnycloud-server | 389 | 931 |
| sunnycloud-blobstore | 342 | 666 |
| sunnycloud-tree | 195 | 654 |
| sunnycloud-transfer | 245 | 503 |
| decoder-runner | 253 | 475 |
| sunnycloud-admin | 108 | 396 |
| sunnycloud-identity | 319 | 362 |
| sunnycloud-sharing | 137 | 242 |
| sunnycloud-sync-feed | 113 | 155 |
| media-api | 166 | 150 |
| sunnycloud-quota | 69 | 119 |
| sync-core | 257 | 81 |
| sc_db | 54 | 80 |
| sunnycloud-http-api | 530 | 53 |
| sunnycloud-vault-service | 48 | 45 |
| sunnycloud-worker | 226 | 40 |
| sync-core-proto | 77 | 24 |
| sc_audit | 29 | 21 |
| mobile_backup | 92 | 14 |
| sunnycloud-settings-testkit | 46 | 13 |
| sc_names | 59 | 12 |
| sunnycloud-daemon | 181 | 11 |
| vault-core | 23 | 7 |
| sc_config | 80 | 7 |
| media-shared | 137 | 7 |
| sunnycloud-settings | 34 | 4 |
| sc_error | 34 | 4 |
| sc_testdb | 5 | 4 |
| sc_ids | 26 | 3 |
| sc_observability | 49 | 2 |
| sync-core-wasm | 14 | 2 |
| sunnycloud-fake-decoder | 52 | 2 |
| contracts | 93 | 1 |
| ipc_schema | 41 | 1 |
| sc_clock | 27 | 1 |
| sc_ratelimit | 28 | 0 |

The slowest groups of tests (binary, tests, summed seconds):

| Binary | Tests | Summed s |
|---|---:|---:|
| sunnycloud-tree::tree | 173 | 654 |
| sunnycloud-transfer::transfer | 194 | 495 |
| sunnycloud-server::pipeline_large_upload_cleanup | 4 | 272 |
| sunnycloud-server::pipeline_small_batch | 6 | 171 |
| sunnycloud-admin::purger | 10 | 166 |
| decoder-runner::video_transcode | 16 | 159 |
| sunnycloud-blobstore::scrub | 15 | 140 |
| media-api::media | 132 | 138 |
| sunnycloud-sharing::share_security | 11 | 120 |
| sunnycloud-sync-feed::feed | 92 | 118 |
| sunnycloud-blobstore::orphan_sweeper | 17 | 98 |
| decoder-runner::image_fidelity | 2 | 95 |
| sunnycloud-sharing::sharing | 87 | 95 |
| sunnycloud-server::pipeline_scrub | 7 | 83 |
| sunnycloud-blobstore::security | 20 | 81 |
| sc_db | 54 | 80 |
| sunnycloud-admin::purger_logs | 10 | 72 |
| sunnycloud-blobstore::writer | 31 | 69 |
| sunnycloud-blobstore::maintenance | 35 | 62 |
| decoder-runner::video_kills | 8 | 61 |

Server-side business logic (blobstore, transfer, tree, sync-feed, sharing, admin, quota, identity, media, vault, http-api, the
`server` binary) is 2,661 tests and 4,277 s. Client and shared crates (decoder, worker, sync-core, daemon, mobile,
settings, shared libraries, contracts) are 1,917 tests and 813 s. Tests that start a database are about 1,700 of
the 4,578 and carry most of the time; 2,731 tests finish in under 0.1 s.

### The shape of the duplication

Four reviews read the test bodies (not only names) of all crates. The same behaviour is proved at several layers:

* **Pipeline tests that start the real server binary** (`server/tests/pipeline_*`, 72 tests, about 770 s summed) mostly
  repeat a component test that uses a stub clock and a real database. Example: `pipeline_small_batch ac5` waits a real 61 s
  for a staged file to expire, then checks that the reaper removed it and released the reservation;
  `components/03_transfer/tests/transfer/reaper.rs:18` does the same in 1 s with a `ManualClock`. The six real-time
  waits are among them.
* **Tests of the shape of things, not of behaviour**: Postgres catalog shape (columns, indexes, policy text, grants), source
  text and crate-graph scans (`cargo tree`, `grep` over the workspace, symbols in a binary), object-safety and `Send +
  Sync` of trait doubles (`contracts`: 85 of 93 tests test their own double), tests of test tooling (fake decoder, settings
  stub, UI driver, `sc_testdb` itself), OS behaviour (`fdatasync`, `statvfs`), tests of a third-party crate (`zeroize`).
  About 315 tests, almost all under 1 s: they cost little time but are not our business logic.
* **Cases of one behaviour in separate tests** that each pay a database clone (`start_refusals` 11 tests, `keyring wrap`
  6, `rls` 4 per crate, `health` 10, `purger_logs` 7, identity `constraints` 13): 228 tests can become 60 table-driven
  tests with the same assertions.
* **Iteration counts above what the acceptance criterion names** (100 repetitions where the AC gives no number, 10,000
  guesses, 300 publishes): about 11 tests, about 150 s. Where the AC text names the number (200 invite races, 1,000
  operations of AC-74, 300 blobs of the scrub, 64 MiB log transfer, 5,000 receipts, 100 MiB resume) the reviews keep it.

### The proposal

| Area | Review file | Removal candidates (owner approves) | Merges (no approval) | Shrinks (same assertions, fewer rounds) |
|---|---|---:|---:|---|
| blobstore, transfer, their pipelines | `test_time_review_blobstore_transfer.md` | 60 tests, 443 s | 39 tests saved, 44 s | 25 s |
| tree, sync-feed, sharing, admin, quota, pipelines | `test_time_review_tree_feed_sharing_admin_quota.md` | 93 tests, 226 s | 69 tests saved, 86 s | 11 tests, about 157 s |
| identity, http-api, media, vault, server binary tests | `test_time_review_identity_http_media_server.md` | 136 tests, 139 s | 90 tests saved, 68 s | none listed |
| decoder, worker, sync-core, daemon, mobile, shared, contracts | `test_time_review_client_shared.md` | 335 tests, 82 s | 30 tests saved, 13 s | none listed |
| **Total** | | **624 tests (13.6%), about 890 s** | **228 tests saved (5.0%), about 211 s** | **about 180 s** |

Each file has, per candidate, the file and line of the test proposed for removal, the test that already proves the same
behaviour (file and line), the acceptance criteria or IT/NFT ids named in their doc comments, and the exact assertion
that would be left unproved if any. Each file also has an "unsure" list (about 250 tests) that is **not** counted and not
proposed.

**What the removals would give in wall time.** Little, by itself: the run is bounded by the 44 s of tests that run alone
and by host CPU. Removing the 25 pipeline tests that wait (about 400 s of idle slot time) frees slots for CPU tests;
removing and merging tests that clone a database saves 0.2 to 0.5 s of CPU each. My estimate is 15 to 25 s of wall
time for all of it. The reason to remove them is the maintenance cost and the false sense of coverage, not the clock.

**Largest single proposals** (details and evidence in the review files):

1. All of `pipeline_tree_conflicts`, `pipeline_tree_feed` and parts of `pipeline_change_feed`, `pipeline_realtime`, and the
   blob/transfer pipelines (`pipeline_large_upload_cleanup`, `pipeline_small_batch`, `pipeline_scrub`, `pipeline_download`,
   `pipeline_large_upload_account`): 48 tests, each with a component test that asserts the same.
2. `contracts` (85 tests of their own trait doubles) and the 76 crate-graph, binary-symbol and source-text scans. Caveat in the
   review: `deny.toml` bans nothing, so these scans are today the only guard of the layering; the release-binary ones are
   already covered by `scripts/ci/check-release-symbols.sh`.
3. Postgres catalog-shape and grant tests (about 60 tests across crates) and query-plan tests on 100,000-row seeds.
4. Tests of test tooling (about 135).

**Waivers.** Removing a test leaves acceptance criteria without a test only where the review file says "unproved". For
those, a waiver row per criterion in the format of `gap-decisions.md` Round 4 (`| Id | What lost its test | Waiver text |`)
is needed with the removal; I did not write any because nothing was removed. The review files list the ids.

## Question 2: stub time instead of real waits

### What the test clock is and what it moves

* Feature `test-clock` (`sc_clock/test-clock`, `sunnycloud-http-api/test-clock`, `sc_config/test-clock`) builds one `OffsetClock`
  as the clock of every component, and `POST /test/clock {"advance_seconds": N}` on `test_clock_addr` moves it.
  `Pipeline::advance_clock` (`server/tests/pipeline_support/gc.rs:64`) wraps it.
* Everything the application reads through `Clock` moves, because SQL never calls `now()` (`scripts/ci/check-no-sql-now.sh`;
  session expiry, receipt TTL, leases, retention compare against a bound timestamp). What only wall time moves: the
  database clock (the 90-day floor of `audit_log_purge` by DB time), the OS clock (file modification times used by the
  orphan sweep age), and the processes' own timers (`tokio::time`: janitor intervals, poll loops).
* **The default workspace run builds no test-clock binary.** Four server test binaries (`test_clock_serve`,
  `pipeline_gc_retention`, `api_services`, `composition_root`) run only in the separate CI step with `--features test-clock`.
  Switching the feature on for the whole run would change what is tested, because several tests exist only without it
  (`test_clock_serve.rs:177`, `worker/tests/clock_poll_release.rs`, `it/worker/clock.rs:119`, `root_support/mod.rs`), and the
  release image check (NFT-SEC-38) depends on the feature staying out of release builds.

### Real waits that remain, by kind

| Wait | Where | Status |
|---|---|---|
| Upload session TTL and staged-file TTL, minimum 1 min (config floor), real binary | `pipeline_large_upload_cleanup` ac5 (88 s), ac68 x2 (62 s), `pipeline_small_batch` ac3 (61 s), ac5 (61 s) | **Not replaced.** The floor is validated by the config table, so a short value needs a product change (a test seam: stop and report). The test clock is not in the default build. The same behaviours are proved in 1 s by component tests with `ManualClock` (`transfer/reaper.rs`, `batch_commit.rs`, `orphan_sweeper/age.rs`): these six are the first removal candidates (about 400 s of idle slot time). |
| `watchdog ac5_a_30_second_job_with_a_3_second_watchdog` | `decoder/tests/watchdog.rs:11` | Kept. A real child process runs 30 s of product time against a 3 s watchdog; the AC text gives both numbers. A 6 s / 0.6 s version has the same 10:1 ratio, but the AC would be rewritten: owner call. |
| `last_admin_races` delayed case | `07_admin/tests/last_admin_races.rs:240` | 100 rounds x two 200 ms lock holds = 40 s of sleeping inside the product wrapper. A shorter hold keeps the invariant but makes the "second call waited" assertion (`slower >= 2 x hold`) sensitive to scheduling on a loaded host; the review proposes 5 rounds instead. |
| `race_move_edit` 60 s bound | `02_tree/tests/tree/race_move_edit.rs` | Unchanged (owner decision). |
| Poll intervals (50 to 200 ms) in about 60 support files | `POLL_EVERY`, `WAIT_POLL`... | These are polls with a hang guard, not production durations. |
| Settle sleeps of 100 to 800 ms | `pipeline_realtime.rs:199,271,354`, `worker/tests/supervisor.rs:130`, `serve_stop.rs:137`, `blobstore reader/window.rs`... | Total under 10 s. Replacing each with "wait for the event" needs a look at the event of each; not done. |
| Component janitor, reaper, receipt TTL, lease, retention, scrub cycle | `03_transfer`, `04_blobstore`, `08_media_jobs`, `07_admin`, `01_identity`, `06_sharing` tests | Already on `ManualClock` (`sc_testdb::clock_at_start`) or a configured interval of 100 ms to 2 s: nothing to replace. |

### What I did not do, and the decisions it needs

* No test was moved to the test clock: it is not available in the default run, and the only tests with real minute-long
  waits are the duplicates proposed for removal. **Decision for the owner:** remove those six (recommended), or enable
  `sunnycloud-server/test-clock` for the whole run and accept losing the `cfg(not(test-clock))` tests there, or lower the
  one-minute config floor behind a test seam.
* No iteration count was cut (those need the owner's word per AC).

## How to reproduce

```bash
cd src
export DATABASE_URL=postgres://postgres:dev@127.0.0.1:57432/postgres   # a throwaway PostgreSQL 18 superuser URL
cargo nextest run --locked --no-fail-fast --workspace
# timeline: a copy of .config/nextest.toml with  [profile.default.junit] path = "junit.xml"  gives per-test start times
```

| Run | Wall | Summed test time | Load average at start | Result |
|---|---:|---:|---:|---|
| Baseline (before) | 671.8 s | 7,870 s | 20 | 1 failed (`probe_bounds`, load) |
| Harness fix only | 470.2 s | 3,810 s | 15 | 1 failed (`plans`, fixed: `synchronous_commit`) |
| Plus priorities | 222.9 s | 4,235 s | 21 | 4,578 passed |
| Plus support fixes (final) | 265.2 s | 5,090 s | 19 at start, 32 at end | 4,578 passed |
