---
title: sccache does not make the first build of a new worktree cheaper; tried and refused
applies_when: somebody proposes sccache or another shared cache of compiled Rust libraries for local builds
source: 2026-12-28, loop 49
---

Measured on rig: with 99 % cache hits the first build of a worktree takes 267 s instead of 265 s of wall time and 1,886 s instead of 2,005 s of
processor time. Two thirds of the work is our own crates, which are built incrementally and are not cached. Numbers and reasons:
`_docs/02_task_plans/rust-shared-build-cache/queue_item.md`. Look again only when outside libraries are most of the build.

When measuring builds on rig, compare the processor time of the systemd scope (`cpu.stat`), not the wall time: the power guard changes the number
of cores, and the compiler runs under the `sccache` server, which `time` does not count.
