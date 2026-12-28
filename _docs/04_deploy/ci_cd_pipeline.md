## Loop-end channel (ordinary product loops)

loop_end_merge: stage+main

## Release version (image build)

`VERSION` of a release image is the tag without `v`, strict `MAJOR.MINOR.PATCH` (`1.2.3`). A `v`-prefixed or pre-release value
(`v1.2.3`, `1.2.3-rc.1`) fails the web build in the api image (`src/web/scripts/version.mjs`, AZ-4433); `0.0.0-ci` and
`dev` are the non-release forms. The release workflow strips the `v` from the tag.

## Local pre-push checks (agent)

The local copy of the CI test jobs (`.github/workflows/ci.yml`) that an agent runs before a commit of application
source and before a push (`autodev/protocols/ci-parity-gate.md`). Run from the repository root with the dev database
(`DATABASE_URL=postgres://postgres:dev@127.0.0.1:57432/postgres`) and a PostgreSQL 18 client on `PATH`.

Always:

1. `scripts/ci/rust-lint.sh` (job `rust-lint`: fmt, clippy legs, sqlx offline data, the SQL checks).
2. `scripts/ci/check-coverage.sh` (jobs `rust-test` and `coverage`: the whole workspace under llvm-cov nextest and the
   75 % / 90 % gate).
3. The feature legs of `rust-test`, from `src/`: `cargo nextest run --locked --no-fail-fast -p sunnycloud-server` with `--features vault`
   and with `--features test-clock`, and `cargo nextest run --locked -p sunnycloud-http-api --features test-clock --lib test_hold`.
   Not `cargo test`: it runs all tests of a component in one process since commit `0104e220` (2026-12-28), and tests that set
   the process-wide log subscriber then fail each other.
4. The quick checks of `supply-chain`: `scripts/ci/check-pinning.sh`, `check-licence.sh`, `check-no-sql-now.sh`,
   `check-db-gates.sh`, `check-audit-sql.sh` (seconds each; a SQL `now()` in a test of commit `f9645d3` reached `dev` unnoticed
   because they were not run locally).

When the change touches them:

| Changed | Run (CI job) |
|---------|--------------|
| a type, doc comment or export under `uniffi::` derives or exports (`src/sync-core*`, `src/mobile_backup`, `src/vault-core` with `uniffi`) — doc comments too, they are copied into the bindings | `scripts/ci/mobile-check-bindings.sh` (`mobile`) |
| `src/vault-core` | `src/vault-core/ci/vault-core-ci.sh native`, `wasm`, `licences` (`vault-core`; `uniffi` when its exports change, `swift` needs macOS) |
| the HTTP API surface or `src/web` | the steps of `src/web/ci/web-ci.sh` (`web`) one by one, the production build with `--outDir` into a temporary folder (`web-ci.sh` does it itself since AZ-4443; the live MVP site is the published folder under `sunnycloud-data/web`, not `src/web/dist`: gotcha `web-dist-is-the-live-mvp-site.md`) |
| `src/decoder`, `deploy/docker/decoder.Dockerfile` | `scripts/ci/decoder-suite.sh IMAGE` on freshly built images (`decoder-suite`) |
| `src/migrations` | `scripts/ci/check-migrations.sh` (`pg18-migrations`) |
| `scripts/ci/**` | `scripts/ci/tests/run-script-tests.sh` (`supply-chain`): only `test-audit.sh` and `test-check-audit-sql.sh` remain |
| `src/Cargo.lock`, `src/deny.toml` | `scripts/ci/audit.sh` (`supply-chain`) |
| `deploy/vault/**`, `.sops.yaml` | `scripts/dev/secrets-check.sh` (`supply-chain`) |
| `deploy/**` (Dockerfiles, compose files, `Caddyfile`, `csp.txt`) | `scripts/ci/check-pinning.sh` (`supply-chain`: every Dockerfile `FROM` and compose `image:` pinned by digest). No other CI check reads `deploy/**`: the Caddyfile, compose, rig and image-content checks were removed (see below); the rig deploy is verified on the rig (`rig_runbook.md`) |

The batch report names every command run and its result (`CI-parity: PASS` plus the list).

## Infrastructure tests removed (owner decision 2026-12-02, AZ-4457)

The owner tests only the product's own logic. Removed from CI and the tree: `deploy/tests/` (Caddyfile, release compose, rig bundle,
image content, database role and build-context checks, `lint.sh`, `from-digests.sh`), `scripts/ci/deploy-tests.sh`, 23 of the 25
tests of the CI scripts, the mobile "seeded failures" step, the decoder image checks and seccomp probe step of the `images` job, and the
`api-test` and `worker-test` legs of `image-build` (only the local Docker stack, `tests/run.sh`, uses those images; it builds them itself).

Every gate stays: clippy and fmt (`rust-lint`), coverage, `check-pinning.sh` (it also checks every Dockerfile `FROM` for a digest, so
the old FROM-digest step needs no copy), licence, no-SQL-now, db-gates, audit-log SQL, `cargo audit` and `cargo deny`, the wasm32 build,
the secret scan, `check-release-symbols.sh` (the `images` job: no `test-clock` symbol in the release api and worker), migrations, the
IT-11 and IT-12 suites, `vault-core`, `mobile` and `web`.

`pipelines-large` (the four 1 GiB cases) is off the PR gate: it runs on `schedule` (nightly, 02:17 UTC, on the default branch) and
`workflow_dispatch` only, and so do `settings-release` and `full-size-tests`: 13 long tests that every other run makes shorter, at
full size (`scripts/ci/full-size-tests.sh`, owner decision D89). The schedule skips every other job. CI does not run `tests/run.sh`.
