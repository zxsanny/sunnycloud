# CI check scripts

CI YAML only calls these scripts (`_docs/04_deploy/ci_cd_pipeline.md`, Principles). Run them locally the same way.

## One-time setup: sqlx-cli

The command-line tool must match `sqlx = "0.9"` (workspace `src/Cargo.toml`). Pinned: `0.9.0`.

```bash
cargo install sqlx-cli --locked --version 0.9.0 --no-default-features --features rustls,postgres
sqlx --version        # sqlx-cli 0.9.0
cargo sqlx --version  # sqlx-cli-sqlx 0.9.0
```

Both scripts refuse to run on any other minor version. Both need a PostgreSQL 18 reachable through `DATABASE_URL`:

```bash
docker run -d --name sunnycloud-pg18 -e POSTGRES_PASSWORD=dev -p 127.0.0.1:5432:5432 postgres:18 -c max_connections=400  # the workspace suite holds ~270 at peak
export DATABASE_URL=postgres://postgres:dev@127.0.0.1:5432/postgres
```

The server must be a throwaway one: the test setups reset the application roles' passwords, switch `fsync` off with
`ALTER SYSTEM` and drop databases by name. They refuse, changing nothing, a server that holds any database other than
`postgres`, `template0`, `template1` and their own `sc_testdb_*` and `sc_db_*` (`src/shared/db/src/test_server.rs`, owner
decision D15). The dev stack's database (`deploy/compose/compose.dev.yml`) also listens on host port 5432: give this
container another host port when both run.

## PostgreSQL 18 client for the restore tests: `SC_PG_TOOLS`

`src/server/tests/pipeline_db_restore.rs` (AZ-3666) runs a real `pg_dump` and `pg_restore` of its test database. The tools come from the directory named by `SC_PG_TOOLS`, or from `PATH` when it is unset; they must be major version 18, and a missing tool fails the test (it is never skipped). They connect through `PGHOST`, `PGPORT`, `PGUSER`, `PGPASSWORD` and `PGDATABASE`, which the tests set from `DATABASE_URL`; the dump goes to stdout and the restore reads stdin.

```bash
scripts/ci/install-tools.sh pg-client-18                 # Ubuntu: apt (sudo), then
export SC_PG_TOOLS=/usr/lib/postgresql/18/bin
```

Without a local client, `SC_PG_TOOLS` may name a directory of wrappers called `pg_dump` and `pg_restore` that run the tool of the same name in the database container, forwarding only `PGUSER`, `PGPASSWORD` and `PGDATABASE` (the container's own socket replaces host and port):

```bash
#!/usr/bin/env bash
exec docker exec -i -e PGUSER -e PGPASSWORD -e PGDATABASE sunnycloud-pg18 "$(basename "$0")" "$@"
```

## `check-migrations.sh`: up, down, up

Applies every migration to an empty database, reverts them all (newest first, one at a time), applies them again, and prints each step. It exits non-zero and names the version when an `up` or `down` file fails, when a file is not part of a reversible `YYYYMMDDHHMMSS_<verb>_<object>.up.sql` / `.down.sql` pair, or when the database already has applied migrations. With zero migrations it prints `0 migrations applied, reverted and re-applied`.

```bash
DATABASE_URL=... scripts/ci/check-migrations.sh
MIGRATIONS_DIR=/path/to/dir DATABASE_URL=... scripts/ci/check-migrations.sh   # default: src/migrations
```

The database is left in the fully migrated state. Drop and recreate it before the next run.

Before step 5 the script runs `ensure-db-roles.sh`: the first migration (`accounts_base`) grants to the role `sunnycloud`, and a plain PostgreSQL service has no application roles (the Compose database gets them from `deploy/postgres/initdb.d/10-roles.sh`). `ensure-db-roles.sh` creates `sunnycloud_migrator` and `sunnycloud` when missing, with the attributes of that init script and no password; it needs `psql` and a superuser `DATABASE_URL`. `rust-lint.sh` calls it before its own `sqlx migrate run`.

## `check-sqlx-prepare.sh`: offline query data is current

Runs `cargo sqlx prepare --check --workspace` in `src/` and fails when the committed `src/.sqlx/` data does not match the compile-time checked queries. The database behind `DATABASE_URL` must already have all migrations applied (run `check-migrations.sh` first, or `sqlx migrate run --source src/migrations`). To refresh the data after changing a query:

```bash
cd src && cargo sqlx prepare --workspace   # then commit src/.sqlx
```

Builds without a database use `SQLX_OFFLINE=true`, which reads `src/.sqlx/`. `WORKSPACE_DIR` overrides the workspace directory (used by the tests).

## Tests of the scripts

Owner decision 2026-12-02 (AZ-4457): the infrastructure tests were removed, among them 23 of the 25 tests of the CI scripts
and every check under `deploy/tests/`. Two tests stay, because they pin the audit gates:

```bash
scripts/ci/tests/run-script-tests.sh   # test-audit.sh (dated advisory ignores) and test-check-audit-sql.sh (append-only audit_log); no database, Docker or cargo
```

The gates themselves (pinning, licence, no-SQL-now, db-gates, audit-sql, audit/deny, wasm build, secret scan, release symbols,
migrations, sqlx data, coverage) all stay in CI; only the tests that proved a gate can fail are gone.

## PR gate: `.github/workflows/ci.yml` and its scripts (AZ-3761)

The workflow only checks out, caches and calls these scripts, each under `watchdog.sh`. Jobs: `rust-lint`, `rust-test`, `pipelines-large`, `full-size-tests`, `settings-release` (nightly and manual), `http-api-suite`, `cli-suite`, `pg18-migrations`, `supply-chain`, `image-build`, `images`, `decoder-suite`, `vault-core`, `mobile`, `web`; triggers: pull request to `dev` and push to `dev` run every job except the nightly ones; `schedule` (nightly) and `workflow_dispatch` run `pipelines-large` (the four 1 GiB cases, off the PR gate since 2026-12-02), `full-size-tests` and `settings-release`, and the schedule skips every other job (`workflow_dispatch` runs them all).

| Script | Job | What it does |
|--------|-----|--------------|
| `setup-rust.sh` | all cargo jobs | `rustup toolchain install` from `src/rust-toolchain.toml`, verifies the pinned channel |
| `install-tools.sh TOOL...` | all cargo jobs | pinned `cargo-deny`, `cargo-llvm-cov`, `gitleaks` (SHA-256 verified downloads), `cargo-audit`, `sqlx-cli` (`cargo install --locked --version`); `pg-client-18` (`rust-test`): the PostgreSQL 18 client from the PGDG apt repository at an exact package version (bump it in the script when PGDG rotates the old version out of its index), its signing key accepted only with the pinned fingerprint, into `/usr/lib/postgresql/18/bin` (the job's `SC_PG_TOOLS`); the versions live in that script |
| `rust-lint.sh` | `rust-lint` | `cargo fmt --check`, clippy `-D warnings` over the workspace, then clippy `-D warnings` of `sunnycloud-server` with `--features vault` (the vault service is linked only with that feature) and with `--features test-clock` (the `-test` images' clock, AZ-4334), then clippy of `decoder-runner` with `--features test-freeze` (the stub binary of the decoder `test-stubs` image exists only with it), `sqlx migrate run`, `check-sqlx-prepare.sh` (needs `DATABASE_URL`) |
| `check-coverage.sh` | `rust-test` | `cargo llvm-cov test --workspace --locked` (lists every test), then 75% overall and 90% per entry of `critical-paths.txt` (an entry may carry its own minimum, `PATH MIN`); prints the measured values |
| (inline `cargo test`) | `rust-test` | after the coverage step: `cargo test --locked -p sunnycloud-server --features vault` over `vault_http`, `vault_report`, `local_commands`, `api_services`, `composition_root`, then `--features test-clock` over `test_clock_serve`, `pipeline_gc_retention`, `api_services`, `composition_root` (the feature-gated server tests the workspace run leaves off) |
| `full-size-tests.sh` | `full-size-tests` (nightly and manual) | the 13 tests that every other run makes shorter, at full size (`SUNNYCLOUD_FULL_TESTS`); fails unless all 13 ran |
| `run-one-test.sh CMD...` | `pipelines-large` (nightly and manual, not the PR gate) | runs one `cargo test ... -- --ignored --exact NAME` (the 1 GiB download and worker ACs, release mode), passes its output through, and fails unless exactly one test passed: a name that matches nothing would otherwise exit 0 with `0 passed` |
| `check-migrations.sh` | `pg18-migrations` | see above |
| `check-it-suite.sh` | `http-api-suite` | runs IT-11-1..20 of `components/11_http_api/tests.md` through `it_suite.py` and the id-to-test map `src/components/11_http_api/tests/it_cases.txt`; prints each case with result and duration; fails on a case with no test, a prefix that selects nothing, an unknown id, a failing run or a case over its max execution time |
| `check-it-suite.sh` (with `IT_SUITE_SPEC`, `IT_SUITE_CASES`, `IT_SUITE_PACKAGE`) | `cli-suite` | the same runner for IT-12-1..19 of `components/12_operator_cli/tests.md` and `src/server/tests/it_cases.txt` over package `sunnycloud-server` (AZ-3813); the parts of a case that need the Compose stack are assigned in `src/server/tests/it12_coverage_map.md` and not run here |
| `check-pinning.sh [ROOT]` | `supply-chain` | `uses:` = 40-hex SHA + `# vX.Y.Z`, images by digest, default `permissions: contents: read`, no fork checkout under `pull_request_target` |
| `check-licence.sh` | `supply-chain` | `LICENSE` matches `licence.sha256`; `COPYING.iOS` checked once it exists |
| `audit.sh` | `supply-chain` | validates the dated ignores in `src/deny.toml` (`added`, `expires`, `why`; not expired; `added` at most 90 days old), passes the same ids to `cargo audit --deny warnings`, runs `cargo deny check advisories bans licenses sources`, then `layering.py`: the dependency layering rules (ADR-009, ADR-015) as cargo-deny bans over normal and build edges, one rule for the whole graph and one per guarded crate tree. A new direct dependent of a wrapped crate is added to its list in that file. `DENY_TOML` and `AUDIT_TODAY` override the file and the date |
| `build-wasm.sh` | `supply-chain` | wasm32 build of `sync-core-wasm` and `sc_ids` |
| `secret-scan.sh` | `supply-chain` | gitleaks over the full history with `gitleaks.toml` (built-in rules plus a task-id allowlist); findings name the file, values are redacted; a shallow clone is refused |
| `build-images.sh` | `image-build` | `build NAME FILE` builds one of the three shipped images (api, worker, decoder; one matrix leg each) and saves it; without arguments it builds all three locally; never pushes. The `-test` images of api and worker are built by `tests/run.sh` for the local Docker stack, not here |
| `desktop-check-settings-deps.sh` | `supply-chain`, `settings-release` | AZ-3910 AC-1: `cargo tree --edges normal,build` of `sunnycloud-settings` for Linux and Windows; fails on an HTTP client (`reqwest`, `hyper`, `ureq`, …) or a GPU renderer (`femtovg`, Skia), naming the crate and its path, or when Slint's software renderer is missing. `SRC_DIR` overrides the workspace |
| `desktop-build-settings.sh OUT_DIR` | `settings-release` (nightly and manual) | AZ-3910 AC-2: `cargo build --profile settings -p sunnycloud-settings`, copies the binary to `OUT_DIR` and writes its size to `OUT_DIR/size.txt` and the job summary |
| `macos-app.sh OUT_DIR` | none (run on a Mac) | AZ-3920: builds `SunnyCloud.app` (daemon, settings window, launch agent); signs with `SUNNYCLOUD_SIGN_IDENTITY` and notarises with `SUNNYCLOUD_NOTARY_PROFILE`, else a development bundle that says so |
| `check-release-symbols.sh TARGET...` | `images` | no `test-clock` symbol in the release binaries of the api and worker images (NFT-SEC-38); the only check of a built image that stays |
| `decoder-suite.sh IMAGE` | `decoder-suite` | builds the `test-stubs` variant (`deploy/docker/decoder.Dockerfile --target test-stubs`, `TEST_STUBS_BASE=IMAGE`: a Rust build of the runner with `test-freeze` and the stub binary plus one layer, no second media build) and runs `cargo nextest run -p decoder-runner --run-ignored only -E 'binary(container) & not test(/::known_failure_/) & not test(/::measure_/)'`: the H3 cases of `components/10_decoder/tests.md` (AZ-3865, AZ-3866), each named `it_10_<n>_...` or `st_10_<n>_...` (cases named `known_failure_*` assert the spec where an owner decision is open, none today; `measure_*` cases are too slow for the gate or only record values, today the 99 zero-filled metadata chunks of IT-10-20, which run the whole 120 s photo wall; both stay out of the gate), on containers the harness starts itself from `DECODER_IMAGE` and `DECODER_TEST_IMAGE` with the production flags of the Compose files (one case checks that the Compose decoder services carry the same isolation flags; their CPU count differs, G-10-9); records values in `<target dir>/tmp/decoder-suite-records.txt`; needs the host reference tools (`install-tools.sh media-tools`); removes its containers (label `sunnycloud-suite=h3`) on exit; never pushes. `DECODER_SUITE_SET=perf` runs the perf cases instead (PT-10-1 and PT-10-3, about 20 min, on the release image only, with plain `cargo test` because PT-10-3 idles 10 minutes, past the nextest timeout; no variant build; it refuses extra arguments, and each case prefix must list exactly one case, so a renamed case fails instead of running nothing): each prints and records its metrics with target, failure threshold and verdict; the bounds fail the case only with `DECODER_REF_HOST=REF-CPU4`, elsewhere every verdict is marked `NOT-RUN(HW-REF)`; PT-10-2 runs only with `DECODER_REF_HOST=REF-CPU4` and needs `DECODER_DS05_BASE` and `DECODER_DS06_BASE` (the 30 s base files, G-10-3); PT-10-1 needs `heif-enc` (`libheif-examples`, not in `install-tools.sh media-tools`) |
| `watchdog.sh [--name N] -- CMD...` | every long step | heartbeat every 30 s (`WATCHDOG_TICK`) with output growth and the step's processor time; STALLED and abort of the whole process group after 120 s without output **and** without processor time (`WATCHDOG_STALL`), exit 124. Fast check: `WATCHDOG_TICK=2 WATCHDOG_STALL=3 scripts/ci/watchdog.sh -- sleep 20` ends with 124; the same around a silent 8 s busy loop (`python3 -c` spinning) ends with 0 |

Tests: `tests/run-script-tests.sh` (run by `supply-chain`) runs the two kept tests, `test-audit.sh` and `test-check-audit-sql.sh`.

Load-sensitive Rust tests (`check-coverage.sh` stops on any failed test): a test that asserts a wall-clock bound that is a documented requirement, or that measures the free bytes of a shared filesystem, runs with nothing else in `src/.config/nextest.toml` (`threads-required = "num-test-threads"`, as `volume_floor`, `writer_floor`, `image_bounds` and the container suite). A wait that only guards against a hang is a named constant far above a slow host (the test's `HANG_GUARD`), never the shared 5 s pool default; DB tests that alter cluster-wide roles take the setup lock `0x5cdb_0001` of `sc_testdb`. A host that other jobs load beyond what nextest controls (`uptime` above 10) can still fail a bound that is a requirement: run the gate on a quieter host and record the load.

Rust integration tests (2026-12-28): a component's test files are modules of one test program, `tests/all.rs` (`autotests = false` in its `Cargo.toml`), because every program is linked on its own: 449 programs became 99, a build went from 27 GB to 11 GB. A new test file needs a `mod` line there; `check-test-programs.sh` (CI job `supply-chain`) fails without it. A test that measures its whole process keeps its own `[[test]]` entry. While you work, `scripts/dev/test-changed.sh` runs the tests of the changed packages and of those that depend on them; CI runs all.

Advisory ignore format in `src/deny.toml`: `{ id = "RUSTSEC-YYYY-NNNN", reason = "added=YYYY-MM-DD; expires=YYYY-MM-DD; why=..." }`.

## `check-wasm-vectors.sh`: native, WASM and UniFFI give the same results

Builds `sync-core-wasm` with wasm-pack and runs the shared vector file (`src/sync-core-wasm/vectors/sync_core_vectors.txt`) through the native, Bun, browser (Chromium, Firefox, WebKit through Playwright) and UniFFI legs; prints `LEG <name> PASS|FAIL|NOT-RUN(reason)` per leg and fails on any difference, naming the case (contract `13_sync_core/wasm_exports.md`). Needs wasm-pack 0.15.x and bun; Playwright from `PLAYWRIGHT_DIR` or `src/web/node_modules`. The UniFFI leg reports `NOT-RUN(EMU)` until an emulator harness exists.

```bash
scripts/ci/check-wasm-vectors.sh                      # browsers that cannot launch are NOT-RUN
scripts/ci/check-wasm-vectors.sh --require-browsers   # a browser that cannot launch fails the gate
```

## Mobile app and native library: the `mobile` job (AZ-4002, E-27/c18)

The Flutter project is `src/mobile/` (Kotlin layer in `android/`, Dart in `lib/`, `test/`). The one Rust library per ABI is `mobile_backup` with feature `uniffi` (sync-core inside); Gradle packages it as `libmobile_backup.so` from `src/mobile/android/app/src/main/jniLibs/<abi>/` (build output, gitignored), and the app loads it through JNA (UniFFI) and `System.loadLibrary` (`TlsTrustBridge`). The versions (NDK `28.2.13676358` at API 30, build-tools, Flutter) are pinned in `mobile-common.sh`; JDK 17 or newer comes from the caller (`actions/setup-java`, Temurin 21). Every script prints each step, runs `cargo` and `flutter` verbosely, and exits non-zero on a failed gate. `ANDROID_HOME` must name the Android SDK; `flutter` and `java` must be on `PATH`.

| Script | What it does |
|--------|--------------|
| `mobile-setup.sh` | Flutter 3.47.7 (download verified against a pinned SHA-256, into `MOBILE_TOOLS_DIR`, default `~/.cache/sunnycloud-mobile-tools`) and, with `sdkmanager`, the NDK, platform 35 and build-tools 36.0.0 |
| `mobile-build-native.sh` | `rustup target add`, then `cargo build --release --locked -p mobile_backup --features uniffi --target T` for `aarch64-linux-android`, `armv7-linux-androideabi` and `x86_64-linux-android` with the NDK clang wrappers at API 30 (the 16 KB link flag is in `src/.cargo/config.toml`), copied to `jniLibs/<abi>/`; then `scripts/licences/notices.sh mobile` writes `assets/licences/notices.txt` (needs `cargo-about`, installed by `mobile-setup.sh`) |
| `mobile-check-alignment.sh PATH...` | AC-2: every LOAD segment of every `.so` (file, directory, or the `lib/*/*.so` of an APK, ours, JNA's and Flutter's) is at least `0x4000` (`llvm-readelf -lW`), plus `zipalign -c -P 16 -v 4` on an APK; fails when below or when nothing was checked |
| `mobile-check-bindings.sh [--update]` | AC-3 (Swift: AZ-3975 AC-3): builds the host cdylib and `uniffi-bindgen` (feature `uniffi-cli` of `mobile_backup`, uniffi 0.32.2, never in a release build), regenerates the Kotlin and Swift bindings (library mode, `--no-format`) and diffs them against `src/mobile/android/app/src/main/kotlin/uniffi/` and `src/mobile/ios/MobileBackup/Sources/MobileBackup/`; `--update` rewrites them (commit the result after every change of the Rust surface). `BINDINGS_DIR`, `SWIFT_BINDINGS_DIR` and `SRC_DIR` override the directories |
| `mobile-check-no-vault.sh` | AC-4: `cargo tree --target T --edges normal,build` of `mobile_backup` with feature `uniffi` for each Android ABI and iOS target; fails when `vault-core` is linked, or `sync-core` is not (an empty listing cannot pass). `SRC_DIR` overrides the workspace |
| `mobile-check-callers.sh [src]` | Every step of the sign-in (AZ-3672 AC-5: the browser's return reaches `exchangeCode`, `setServer` and `signOut` are channel commands, the core is built over the token vault, the Rust session renews tokens through `on_rotated`) and of the backup (AZ-3673 AC-6: app open, photo trigger, catch-up and large backup reach `backUp` → `BackupRunner` → `runBackup`; the runner's changes go out as snapshots on the status EventChannel) has a caller; reads only app sources, no tests or generated bindings |
| `mobile-build-app.sh debug\|release` | AC-1: `flutter build apk -v` over the built libraries (Gradle fails when one is missing), then `mobile-check-apk.sh`. Release without `android/key.properties` is signed with the debug key and is not shippable (the Play keys are the owner's; the file is gitignored and names `storeFile`, `storePassword`, `keyAlias`, `keyPassword`) |
| `mobile-check-apk.sh APK` | `minSdkVersion` 30, no `android:process` in the manifest (one process), `lib/<abi>/libmobile_backup.so` for every ABI, with exports of the vault when `MOBILE_VAULT=1` and none otherwise, then `mobile-check-alignment.sh`, and `check-notices.sh mobile` on the notices asset in the APK |
| `mobile-test.sh` | `flutter analyze`, `flutter test -v`, host cdylib, and the Kotlin unit tests (`gradlew :app:testDebugUnitTest`) that load it through JNA and call `BackupCore.status` without a server; with `MOBILE_VAULT=1` only the Kotlin tests of the vault channel |
| `ios-build-native.sh` | AZ-3975 AC-1 (macOS with Xcode; elsewhere `NOT-RUN(H-IOS)`): `mobile_backup` with feature `uniffi` as a static library for `aarch64-apple-ios` and `aarch64-apple-ios-sim`, packed with the binding headers into `src/mobile/ios/MobileBackup/Frameworks/MobileBackupFFI.xcframework` |
| `ios-test.sh` | AC-1, AC-2 (macOS): links the Swift package for a generic iPhone, then runs its tests (`BackupCore.status` without a server, the Keychain store) on a simulator it creates and deletes |
| `ios-check-licences.sh` | AC-4: `cargo deny check licenses` over both iOS graphs; runs on any host |

The app of v1.2 (AZ-4025): with `MOBILE_VAULT=1` the native and app scripts build it from the crate `mobile_vault`, which holds the vault core beside the uploader. CI does that in the job `mobile-vault`, beside `mobile`. `mobile-check-bindings.sh` covers the Kotlin of both.

Laptop run, in the job's order (from the repository root):

```bash
export ANDROID_HOME=~/Android/sdk JAVA_HOME=/path/to/jdk21 PATH=/path/to/flutter/bin:$JAVA_HOME/bin:$PATH
scripts/ci/mobile-setup.sh && scripts/ci/mobile-build-native.sh && scripts/ci/mobile-check-no-vault.sh
scripts/ci/mobile-check-bindings.sh && scripts/ci/mobile-build-app.sh debug && scripts/ci/mobile-build-app.sh release
scripts/ci/mobile-test.sh
```

The device error for a 4 KB library on a 16 KB device (`dlopen failed: empty/missing DT_HASH/DT_GNU_HASH`) does not name alignment, so `mobile-check-alignment.sh` is the diagnostic. The emulator harness (E-27/c19) and the iOS static library (E-28/c03) are not part of this job.
