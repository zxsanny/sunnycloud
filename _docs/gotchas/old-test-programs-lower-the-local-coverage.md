---
title: Test programs of older builds in src/target/llvm-cov-target lower the local coverage figure
applies_when: check-coverage.sh reports less coverage than the last batch, or lists well tested code as not run
source: 2026-12-16, implement batch 236
---

`cargo llvm-cov report` reads every test program in `src/target/llvm-cov-target/debug/deps`, also those of earlier builds.
When the code of a component changed since, the functions of its old builds count as never run. In batch 236 the gate reported
86.46% instead of about 88%, and `03_transfer` looked 68% covered. With its current programs alone it had 95.29%.

Run `cargo llvm-cov clean --workspace` (in `src/`) before the run whose figure matters; it costs one full instrumented build.
CI starts with an empty folder and is not affected. The folder also grows: 97 GB on 2026-12-16.

Without a clean (loop 14, 2026-12-22; seconds, not a full build): a full run that has just passed leaves its profile in
`llvm-cov-target/src.profdata`. Export it with the programs this run linked (`find ... -newermt '<start of the run>'`, plus the
newest of every other name), then apply the gate to that file:

```bash
llvm-cov export --summary-only -instr-profile=src.profdata -ignore-filename-regex='(/\.cargo/registry|/rustc/|/tests/|/target/)' \
  $(sed 's|^|-object target/llvm-cov-target/debug/deps/|' current.txt) > summary.json
COVERAGE_SUMMARY_JSON=$PWD/summary.json scripts/ci/check-coverage.sh
```

It showed 98% and 92.6% where the gate had said 58% and 87% (two builds of component 11 in the folder).

**The other half (2026-12-29).** The `*.profraw` files of earlier runs stay there too, because `check-coverage.sh` runs with
`--no-report`, and count for the next report: a line that only an older run reached still shows as covered. And after a change of the
Rust version the report stops with "raw profile version mismatch … no profile can be merged", although every test passed. A true
local figure comes from an empty folder: `CARGO_LLVM_COV_TARGET_DIR=<new folder>` before the script. CI always starts empty.

**Lines inside `log_warn!`, `log_info!` and `log_debug!` count as not run, also when they ran** (Rust 1.97 and 1.100; from 1.100 the
message line too). `tracing::event!` repeats its arguments in a branch that never runs. `log_error!` binds them first and is counted.
