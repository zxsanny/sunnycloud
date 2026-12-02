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
3. The feature legs of `rust-test`: `cargo test --locked -p sunnycloud-server --features vault` and
   `--features test-clock` on their test targets, and `cargo test --locked -p sunnycloud-http-api --features test-clock --lib test_hold`.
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
| `scripts/ci/**` | `scripts/ci/tests/run-script-tests.sh` (`supply-chain`) |
| `src/Cargo.lock`, `src/deny.toml` | `scripts/ci/audit.sh` (`supply-chain`) |
| `deploy/vault/**`, `.sops.yaml` | `scripts/dev/secrets-check.sh` (`supply-chain`) |
| `deploy/**` (Dockerfiles, compose files, `Caddyfile`, `csp.txt`, `deploy/tests/**`) | `scripts/ci/deploy-tests.sh` (`images`): `lint.sh`, `check-from-digests.sh`, `check-caddyfile.sh`, `check-release-compose.sh`, `check-rig-bundle.sh` (AZ-4444, AZ-4447, AZ-4448: the same five run in CI; the last covers `deploy/rig/`, the rig deploy of `rig_runbook.md`) |

The batch report names every command run and its result (`CI-parity: PASS` plus the list).
