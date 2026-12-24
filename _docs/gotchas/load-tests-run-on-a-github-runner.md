# Load tests of the sync client run on a throwaway GitHub runner

**Seen**: 2026-12-23. zxstation's log stops at 14:50:35 UTC, 6 s after a download trial with a simulated network delay began; it
was back at 14:56:45. The cause is unknown. rig serves the live Drive and lost power the same day when a build overloaded its UPS
(`rig-ups-overload-during-build.md`), so it is no place for a load test either.

**Do**: push a branch `bench/...` with a workflow that runs on that branch only. The server runs on the runner, the daemon in a
network namespace behind `tc netem` (10 ms each way, 1 Gbit/s). Branch `bench/loop-33-small-files` has the whole setup
(`bench/run.sh`, `agent.py`, `smoke.py`). It is never merged. Compare builds on the same runner only: two runners differed by 10 %.

**Traps**: a web sign-in lasts 15 minutes, so sign in again before each round. The peak memory is `VmHWM` in `/proc/<pid>/status`;
`rss` at the end is much lower.
