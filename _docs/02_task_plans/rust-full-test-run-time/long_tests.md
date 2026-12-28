# The long tests: what to run every day and what at night

Decided by the owner on 2026-12-28 (D89 in `_docs/OPERATOR_TODO.md`): yes, all 13 tests of the first table. The everyday size is
the default; `scripts/ci/full-size-tests.sh` sets `SUNNYCLOUD_FULL_TESTS` and runs all 13 at full size, nightly in CI (job
`full-size-tests`) or by hand.

Seconds: "in the run" is the second full run of 2026-12-28 (18 tests at once, 2 to 15 cores under the power guard); "alone"
is the same test by itself. A test takes 2 to 4 times as long in the run because it shares the processor.
"Everyday" seconds are the estimates of the proposal. Measured on 2026-12-28: the 12 everyday versions together take 12 s and the 13
full sizes 132 s, each set with nothing else running.

## Decided: a short version every day, the full size every night

No acceptance criterion of the product (`acceptance_criteria.md`) names a size that the short version changes; for the listing,
AC-6 names 10,000 entries for its speed, which the performance test measures. Today's sizes come from the test plans
(`_docs/02_document/tests/`, `_docs/02_document/components/*/tests.md`) and task files, which would then say both sizes.

| Test | In the run | Alone | Serves | Size today | Everyday size | Everyday, about | What the short version no longer catches the same day |
|---|---:|---:|---|---|---|---:|---|
| tree `publish_concurrency::fifty_concurrent_commits_…` | 278 s | 119 s | AC-69 (names 50 commits at once), IT-02-13 | 50 writers, 100 repetitions | 50 writers, 10 repetitions | 28 s | An ordering fault that shows in fewer than about 1 of 10 repetitions |
| sharing `enumeration::ten_thousand_guesses_…` | 170 s | 50 s | AC-12, AC-20, NFT-SEC-17 | 10,000 guesses | 1,000 guesses (the limit trips at 101) | 25 s | An answer that differs for fewer than about 1 of 1,000 wrong tokens |
| admin `drain::it_07_9_purger_drains_…` | 167 s | 60 s | AC-27, AC-30, IT-07-9 | 10,000 files | 1,000 files (20 batches of 50) | 25 s | A purge that gets slow or loses rows only on a large account |
| tree `reader_listing::ds02_lists_in_ten_default_pages_…` | 103 s | 42 s | AC-6 (listing 10,000 entries), DS-02 | 10,000 entries, 10 pages | 3,000 entries, 3 pages | 35 s | A fault that needs more than 3 pages; the listing speed has its own performance test |
| sharing `token_strength::ten_thousand_tokens_…` | 95 s | 24 s | AC-12, NFT-SEC-16 (its step 2 names 10,000) | 10,000 tokens | 2,000 tokens | 25 s | A weak bias in the random letters: the statistical check gets weaker with fewer tokens |
| identity `account_creation_race::concurrent_redemptions_…` | 66 s | 18 s | AC-75 (names 2 at once), IT-01-8 | 200 rounds with 2 and with 16 racers | 20 rounds each | 8 s | A double account in fewer than about 1 of 20 races |
| sync-core-proto `planner_property::invariants_hold_…` | 62 s | 18 s | AC-3, AC-52, IT-13-1 | 20 seeds, 1,000 runs each | 20 seeds, 1,000 runs each, 1 of them large instead of 10 (100 runs never gave up, which the test must see) | 7 s | A planner fault that needs a rare order of failures in a large file |
| decoder `video_transcode::a_long_saturating_clip_…` | 54 s | 13 s | AZ-3862 (at most 10 Mbit/s) | 20 s of 720p | only at night; the 4 s clip of 1080p stays | 0 s | A bit rate that creeps over the limit only after some seconds |
| admin `last_admin_races::with_a_delay_after_the_lock_…` | 50 s | 42 s | AC-23, ST-07-3 | 100 rounds, two waits of 200 ms each | 5 rounds | 3 s | Little: the wait makes the race certain in every round |
| admin `resume::it_07_10_a_failure_at_each_hook_…` | 49 s | not measured | AC-27, IT-07-10 | 500 files in each round | 100 files in each round (2 batches) | 12 s | A resume fault that needs more than 2 batches |
| excel `whatever_three_people_do_at_once_…` | 49 s | not measured | the joint Excel editor (AZ-4771 to AZ-4774) | 40 random games of 200 steps | 10 games of 200 steps | 12 s | A rare mix of edits after which two people see different workbooks |
| transfer `reaper_race::session_reaper_racing_commit_upload_…` | 30 s | not measured | AC-68, AC-74, IT-03-9 (its case b names 500) | 500 rounds | 50 rounds | 3 s | A race lost in fewer than about 1 of 50 rounds |
| sync-feed `stamp_concurrency::fifty_writers_…` | 24 s | not measured | AC-69 (names 50), IT-05-2 | 100 rounds | 10 rounds | 3 s | As the first row |

Together about 1,200 s of the 5,053 s of summed test time become about 190 s. With 18 tests at once that is at most about
55 s of the 347 s of the full run. The first row matters most: it alone runs from second 47 to second 325, so no full run can be
shorter than about 325 s under the present power limit while it stays as it is.

At night the full sizes run in GitHub Actions, where a nightly run exists already (`ci.yml`, today for `pipelines-large` only).
A fault that only the full size finds is then seen the next morning instead of before the push.

## No change proposed

| Test | In the run | Why it stays |
|---|---:|---|
| decoder `image_fidelity::every_exif_orientation_…`, `a_set_of_heic_photos_…` | 94 s, 61 s | One case per orientation and size: each proves something else |
| server `ac68_sigkill_during_the_commit_…` | 72 s | Waits for the shortest upload lifetime the settings allow, one minute |
| sync-feed `hold_exhaustion::thousand_reads_…` | 57 s | ST-05-3 is about the memory of 10,000 reads: a smaller number proves nothing about it |
| daemon `moves::a_folder_without_a_stable_id_…` | 50 s | Builds a synced folder of 2,000 files. I found no plan that names the number and did not try a smaller one |
| transfer `batch_replay::…500_small_files`, `batch_commit::…498_of_500` | 47 s, 46 s | 500 is the largest batch the server takes (IT-03-8) |
| decoder `image_render`, `probe_bounds`, the 4 s clips, `nvenc_probe` | 42 to 22 s | One case per format, or a limit that is measured |
| server `pipeline_data_servers`, `composition_scheduling` | 39 s, 28 s | Whole servers are started; nothing is repeated |
| blobstore `orphan_sweeper::*` | 33 to 21 s | Several cases each, nothing repeated |
| transfer `erase::…`, `real_plan::…`; tree `publish_batch::…` | 32, 21, 26 s | 3 to 8 s alone |
| decoder `watchdog::ac5_a_30_second_job_with_a_3_second_watchdog_…` | 30 s | The criterion names both numbers. 6 s with 0.6 s would prove the same if you change the criterion |
| vault-core `ten_thousand_seeded_passphrases_…` | 26 s | The criterion names 10,000 (AZ-4008 AC-3) |
