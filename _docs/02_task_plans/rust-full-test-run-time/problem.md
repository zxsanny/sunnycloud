---
loop: 48
branch: dev
---
# The full Rust test run is short again

## Problem
On 2026-12-03 the full workspace run took 172.5 to 176.8 s for 3,743 tests (`test_time_analysis.md`, "Applied on
2026-12-03"). Measured in December 2026 on the same host it takes far longer:

| Run | Tests | Wall | Summed test time | CPU time |
|---|---:|---:|---:|---:|
| 2026-12-03, up to 18 tests at once | 3,743 | 172.5 to 176.8 s | 3,366 s | not recorded |
| December, HEAD, limited to 12 cores | 5,004 | 400 s | not recorded | not recorded |
| 2026-12-27, commit c6c35c47, limited to 8 cores | 4,502 | 799 s | 5,819 s | 2,146 s |

The runs differ in core limit, database container and host load, so the growth is not proven to be a regression. The last
run used under 3 of its 8 cores on average (2,146 s of CPU in 814 s), so most of its time was waiting, not computing.
115 of its tests took over 10 s and make 3,706 s of the 5,819 s. The longest:

| Seconds | Test |
|---:|---|
| 181 | tree `publish_concurrency::fifty_concurrent_commits_feed_each_seq_once_in_order_one_hundred_times` |
| 173 | blobstore `termination::a_run_ends_while_blobs_keep_arriving_and_reports_exactly_the_damaged_ones` |
| 111 | admin `drain::it_07_9_purger_drains_every_hook_in_order_and_finalizes_last` |
| 101 | transfer `commit_resume::commit_upload_after_a_resume_by_key_commits_the_source_file` |
| 90, 88 | sync-core `hash_resume`, two tests |
| 75 | blobstore `rewrite::of_two_concurrent_writers_of_one_index_exactly_one_content_wins_and_every_read_returns_it` |
| 74 | server `ac68_sigkill_during_the_commit_leaves_either_a_whole_revision_or_a_cleaned_up_upload` |

## Outcome
The cause of the longer run is known and written down, and what can be fixed without weakening a test is fixed. For each
test that is long because of its number of rounds or its data size, the owner has a proposal: a short version for everyday
runs, the full version nightly.

## Code sections
`src/.config/nextest.toml`; `src/shared/testdb/`; the tests above; `.github/workflows/ci.yml` (a nightly run exists for
`pipelines-large` only); `test_time_analysis.md` ("How to reproduce", and "Question 2" for the real waits that remain).

## Acceptance checks
1. One run with the settings of 2026-12-03 (18 tests at once, no core limit below that) is recorded with wall, summed and
   CPU time, and with what the tests wait for: database, disk, timers, or turns to run alone.
2. Each cause found is fixed, or listed with the reason it stays.
3. The list of long tests gives, for each: seconds, the acceptance criterion it serves, the proposed everyday size, and
   what the short version would no longer catch.
4. After the changes a second run under the same conditions is recorded beside the first.

## Needs
A quiet host; heavy runs only through `scripts/dev/rig-run.sh`.

## Constraints
No test is shortened, moved to nightly or removed before the owner approved it on the list. A size named by an acceptance
criterion stays unless the owner changes the criterion.

## Flagged concerns
| Concern | Owner | Status | Severity |
|---|---|---|---|
| rig may not run at the full 18 cores of 2026-12-03 (weak UPS, 400 W for the whole server), so check 1 is met with 18 tests at once under `rig-run.sh`, and the core limit actually reached is recorded | operator, until the server moves (about mid-January 2027) | accepted-risk | Low |

## Expected results
The acceptance checks above are the expected results; no new product input or output. No product acceptance criterion changes.
