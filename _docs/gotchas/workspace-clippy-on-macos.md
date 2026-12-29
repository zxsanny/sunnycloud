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
  pinned toolchain named (`cargo +1.100.1 install sqlx-cli --locked --version <SQLX_CLI_VERSION> --no-default-features
  --features rustls,postgres --root src/target/ci-tools`): outside `src/` the Mac's default toolchain is older.
- Tests that fail on the Mac whatever the change (seen 2026-12-20, batch 279): 11's `auth_before_body` (reads
  `/proc/self/status`); the server's `with_no_ca_loadable_*` tests in `doctor_findings`, `doctor_preflight` and
  `serve_start` (macOS ignores `SSL_CERT_FILE`, so the system CAs still load); and the server's
  `pre_flight_lists_the_key_and_volume_checks_and_never_dials_the_database` while the Mac's disk has less free space than
  the blob volume floor (10 GiB). Run test suites with `--no-fail-fast`, or cargo stops at the first failing target and
  the rest never run.
- `scripts/ci/check-migrations.sh` runs `psql -f <host file>`; a `psql` wrapper that runs inside the database container
  must feed such a file through stdin (the container cannot see host paths).
- The web client (`bun run gen:api`): the Mac's bun 1.3 cannot read `bun.lock` v2 written by the pinned bun 1.4.5, so
  `bun install --frozen-lockfile` fails. Without upgrading bun: run an unchanged copy of `src/web/scripts/gen-api.mjs` in a
  scratch folder holding `openapi/`, `src/lib/api/generated/` and an npm install of the exact versions in `bun.lock`
  (`openapi-typescript`, `typescript`, `@redocly/openapi-core`). First check the copy reproduces the committed client from
  the committed snapshot byte for byte, then run it on the new snapshot. The snapshot itself comes from
  `cargo run -p sunnycloud-http-api --bin openapi_diff -- print`, checked with `bun scripts/openapi-drift.mjs`.
