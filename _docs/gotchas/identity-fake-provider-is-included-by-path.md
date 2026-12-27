---
title: 01's in-process provider (tests/support/provider.rs) is also compiled by 07_admin's dev_seed test through #[path]; its child modules need an explicit #[path]
applies_when: adding a module, file or dependency to src/components/01_identity/tests/support/provider.rs
source: 2026-12-20, loop 10 (AZ-4722), batch 278
---

- `src/components/07_admin/tests/dev_seed/main.rs` includes `../../../01_identity/tests/support/provider.rs` with
  `#[path]`. A file loaded by `#[path]` resolves a plain `mod child;` beside itself (`support/child.rs`), while the
  same file loaded as `support/provider.rs` resolves it under `support/provider/child.rs`.
- So every child module of `provider.rs` carries `#[path = "..."]` (relative to `support/`), as `mini_http` and
  `offline` do. Without it `cargo fmt --all --check` fails with "failed to resolve mod" and 07's test does not build.
- After a change there, also build `cargo test -p <07_admin package> --test all dev_seed::`.
