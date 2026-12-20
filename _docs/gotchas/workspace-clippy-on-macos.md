---
title: Workspace clippy (rust-lint step 2) cannot pass on macOS; lint there with --keep-going and read which crates failed
applies_when: running scripts/ci/rust-lint.sh or `cargo clippy --workspace` on the Mac
source: 2026-12-20, loop 10 (AZ-4722), batch 276
---

- These targets use Linux or Windows APIs and do not compile on macOS, whatever the change: `decoder-runner`
  (`prctl`, `O_PATH`), `sunnycloud-worker` and `sunnycloud-fake-decoder` (`rustix` `mknodat`, scratch resolve),
  `sunnycloud-settings-testkit` (no macOS window backend) and 04's test `tests/security/watch.rs` (`inotify`).
- 04's `src/volume_facts.rs` trips `clippy::unnecessary_fallible_conversions` on macOS only (`statvfs.f_type` is
  already `u64` there), and that stops clippy before it reaches 04's dependents (the server and the others).
- On the Mac: `cargo clippy --workspace --all-targets --locked --keep-going -- -D warnings
  -A clippy::unnecessary_fallible_conversions`, then list the failing crates
  (`grep '^error: could not compile'`) and the error files (`grep -- '-->'`): only the targets above may appear.
  Linux CI (and zxstation) still runs the canonical `rust-lint.sh`, without the allow.
- `scripts/ci/install-tools.sh` refuses anything but Linux x86_64. For sqlx-cli run its cargo line by hand with the
  pinned toolchain named (`cargo +1.97.1 install sqlx-cli --locked --version <SQLX_CLI_VERSION> --no-default-features
  --features rustls,postgres --root src/target/ci-tools`): outside `src/` the Mac's default toolchain is older.
