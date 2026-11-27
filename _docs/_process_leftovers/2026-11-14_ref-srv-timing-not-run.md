# Reference-server timing rows not run (REF-SRV)

**Timestamp**: 2026-11-14
**Blocked action**: run the timing halves of the server performance suites on the reference server (`tests/environment.md`, env `C-REF`) and record the results
**Reason**: REF-SRV does not exist yet; its model and availability are owner items (performance gaps G1, G11; E-31/c01). Timing measured on the developer workstation is never reported as a pass.

## Rows waiting (all `#[ignore = "NOT-RUN(HW-REF)…"]` in the tree)

| Suite | Tests | Task |
|---|---|---|
| 02 tree | PT-02-1 (`reader_listing`), PT-02-3 (`perf_publish`), PT-02-4 cascade and batch rows | AZ-3719 |
| 03 transfer | PT-03-1..4 (`tests/perf/`; harness never executed), PT-03-5 download half (`tests/download_memory.rs`, release only) | AZ-3759 |
| 06 sharing | PT-06-1..3 timing halves (`tests/share_perf/`, print per-metric verdicts and the host line) | AZ-3703, AZ-3704 |
| 04 blobstore | perf ×4 and `reader_gib` (release-only) | earlier 04 tasks |
| 09 worker supervisor | PT-09-1 (2,000 photo jobs of 3 MiB, FD 50 ms per render, one supervisor slot: time per job above FD <= 150 ms, >= 3 jobs/s, RSS <= 128 MiB, CPU < 50% of a core; `test_pt_09_1_the_supervisors_overhead_memory_and_cpu_stay_within_their_bounds` is `NOT-RUN(HW-REF)`, the functional case records the values measured on any host in metrics.json `measurements`), PT-09-3 (DS-25 through the supervisor: peak RSS <= 128 MiB; `test_pt_09_3_the_supervisors_peak_rss_stays_within_128_mib` is `NOT-RUN(HW-REF)`, the functional case checks < 256 MiB and records the peak). Need the H2 settings on REF-SRV/REF-CPU4 | AZ-4392 |
| 09 worker supervisor | PT-09-2 (two pairs: the 1.7 throughput ratio, target 1.9; `test_pt_09_2_the_second_pair_raises_throughput_by_at_least_1_7` is `NOT-RUN(HW-REF)`, the functional case records the ratio measured on any host in metrics.json `measurements`). Needs the H2 settings and the second pair (`compose.h2.yml` profile `pair2`) on REF-CPU4 | AZ-4391 |
| 12 operator CLI | PT-12-1 (command latencies with DS-29 500 accounts and the DS-11 tree of 100,000 files; api under 1 GiB during `doctor`), PT-12-2 (10 idle minutes, 20 accounts: CPU, queries per janitor cycle, cycle p95, scheduler connections). Not written yet: two `NOT-RUN(HW-REF)` markers in `tests/consumer/suites/operator_cli/test_operator_cli.py`; they need the `perf` profile of `tests/run.sh` and the DS-29/DS-11 generators | AZ-3815 |

## Replay

On REF-SRV: `cargo test --release -p <crate> --test <binary> -- --ignored --nocapture` for each row; record host line, numbers and verdicts in the task specs and the component `tests.md`; calibrate PT-02-3 targets; then delete this leftover.
