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
