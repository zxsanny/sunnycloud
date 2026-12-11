# /develop fills to 100 % during a batch (parallel Rust workers plus image builds)

**Seen**: 2026-12-01, batch 154. `/develop` (1.8 TB, shared with other projects) had 174 GB free before the batch; three
worker target folders (`src/target/w<batch>-*`, 4-6 GB each), the coverage build (`src/target/llvm-cov-target`, 83 GB) and
the e2e image builds took it to 0. Every `cargo` leg then failed with "No space left on device" and the core run died in
`ffmpeg`; the failures looked like code failures.

**Check first**: `df -h /develop` before the check sequence and when a leg fails fast with exit 101 or an I/O error.

**Repair**: delete the worker folders `src/target/w*` as soon as the workers are done (the parent does it before the check
sequence, not after). `docker builder prune` only if `docker system df` shows reclaimable cache of this project.

**Seen again**: 2026-12-11, batch 189: 32 GB free, `src/target` at 600 GB, of it `debug/incremental` 192 GB, `debug/deps` 205 GB
and `llvm-cov-target` 200 GB. Old generations are never removed by cargo. `rm -rf src/target/debug/incremental` is safe while no
cargo runs on the host (builds in containers do not use it) and costs only the next incremental build.
`rm -rf src/target/llvm-cov-target` is as safe and costs one slow coverage run.

**Also on this host**: other sessions run `initdb` loops, so IO pressure (`/proc/pressure/io`) can stay at 20-50 %; stack
resets (`db-restore`, `api-variant`) then exceed their 180 s limit and show as setup or teardown errors, not as failed
tests. Rerun the suites that errored instead of the whole profile. Never `pkill -f` a pattern that is in your own command
line (it kills the calling shell); use the pid.
