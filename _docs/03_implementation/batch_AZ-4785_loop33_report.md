# Batch AZ-4785, AZ-4786 (loop 33, branch loop/33-small-file-downloads): small files download three times faster

Named by ticket, not by number: this loop ran in its own worktree.

| Ticket | Verdict |
|---|---|
| AZ-4785 find where the time goes | done; causes are in AZ-4786 "Measured causes" |
| AZ-4786 make it three times faster | done, 3.2 times |

## What was built
- `change_applier/downloads.rs`: 32 downloads at once instead of 4; the disk sync of a file is part of its own download.
- `sync-core/src/download.rs`: at most 4 files of more than one block are fetched at once.

## How it was measured
By hand on GitHub-hosted runners (4 processors, ext4 on a virtual disk, sync of a new 100 kB file 0.18 to 0.40 ms), 1 Gbps and
20 ms round trip by `tc netem`, release builds, a new device per run, every hash checked. The setup is on the branch
`bench/loop-33-small-files`, never merged. Compare numbers of one run only: the runners differ.

**Baseline with timers (AZ-4785, run 51370631305).** 2,000 files: 32.26, 31.66, 31.64 s. 200 files: 3.66, 3.50, 3.44 s.

| Step, 2,000 files, run 2 | Seconds |
|---|---|
| start-up to the first listing | 0.14 |
| listing of the server's folders (100, one by one) | 2.35 |
| merge and start of the applier | 0.05 |
| placing the rows; each new folder is listed again | 2.41 |
| waiting for downloads (`get_revision` 23.1 ms, content 28.8 ms per file, 4 at once) | 24.60 |
| `sync_all` | 1.04 |
| index writes | 0.37 |
| `place`, checks, temp files, renames | 0.61 |
| **explained** | **31.57 of 31.66 (99.7 %)** |

**Variants, 2,000 files (run 51374378314; it stopped after 13 of 15 because the test's sign-in expired).** Today 34.3, 36.7,
32.5 s; 32 at once 11.2, 10.5, 9.7 s; with the sync in the download: 16 at once 12.2, 12.5, 12.4 s, 32 at once 10.0, 9.7 s,
64 at once 9.1, 8.8 s. 32 is the smallest that reaches the goal.

**Files of 20 MiB, 40 of them, median of 5 (run 51385352826).** Today 7.68 s; 32 at once 8.18 s; 32 at once with 4 places for large
files 7.48 s. On a runner with a slower disk (51382434830) 32 at once without places was 24 % slower than today.

**Final, commit ca195d1d against `dev` with timers (run 51388635164), median of 3:**

| Set | Before | After | Peak memory before / after |
|---|---|---|---|
| 2,000 small files | 31.48 s | **9.89 s** | 30 / 47 MiB |
| one file of 1 GiB | 27.64 s | 27.54 s | 24 / 26 MiB |
| 40 files of 20 MiB | 8.23 s | 8.53 s | 37 / 74 MiB |

## Acceptance criteria
| AC | Evidence |
|---|---|
| 4785 AC-1 to AC-4 | the tables above; AZ-4786 "Measured causes" |
| 4786 AC-1 a third of the time | 9.89 of 31.48 s (31 %) |
| AC-2 hash and sync first | `content_that_does_not_match_never_gets_the_name`, `content_that_is_not_on_the_disk_never_gets_the_name` (new) |
| AC-3 killed at any step | `a_stop_before_the_rename_…`, `a_stop_after_the_rename_is_noticed`, `at_the_start_old_temp_files_go_…`; smoke walk: two kills |
| AC-4 the user's file stays | `an_edit_during_the_download_is_not_replaced`, `a_name_taken_by_a_local_file_waits_for_it`; smoke walk |
| AC-5 one file fails | `one_file_that_cannot_be_downloaded_does_not_stop_the_others` (new) |
| AC-6 one large file, bounded memory | table above; `at_most_four_files_of_more_than_one_block_are_fetched_at_once` (new) |

## Checks
Full CI on ca195d1d (run 51388620894): 26 of 26 jobs, among them lint, all tests, coverage, images, mobile. `CI-parity: PASS`.
`dev` moved by three commits (loop 32: test stack and docs) after this branch began; they merge without a conflict and touch none of
its files. The branch was pushed already, so it was not rebased.

## Code Review Verdict: PASS (`reviews/batch_AZ-4785_loop33_review.md`)

## Discovered during implementation
| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Many files of 20 MiB got slower with 32 at once | AC-6 names one large file only | fixed: 4 places for large files | clear |
| 2 | One large file uses a third of a 1 Gbps link, block by block; AC-2 of the project asks for 90 % | out of scope | `backlog/large-file-download-speed.md` | clear |
| 3 | Folders are listed twice, one after the other: half of the time that is left | "Stop when AC-1 is met" | `backlog/hygiene.md` entry 4 | clear |
