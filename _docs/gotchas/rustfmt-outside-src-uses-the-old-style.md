---
title: rustfmt run outside src/ misses src/rustfmt.toml and reformats files the change never touched
applies_when: formatting Rust files of this repository
source: 2026-12-20, loop 10 (AZ-4723)
---

- The format config is `src/rustfmt.toml` (`edition = "2024"`). A `rustfmt` call made from the repository root does
  not find it: imports come out in the old order (`{rollup, FileHash}` instead of `{FileHash, rollup}`), and
  `cargo fmt --all --check` then fails.
- `rustfmt` follows `mod` lines: a `lib.rs`, `mod.rs` or test `main.rs` handed to it formats every module under it,
  so one wrong call touched 150 files that the change did not edit.
- Format from `src/` only: `cd src && cargo fmt --all` (HEAD is format-clean, so it changes only the files the work
  changed), then `cargo fmt --all --check`. Before a commit, `git diff --name-only` must list only the files the task
  edited.
