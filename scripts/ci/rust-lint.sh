#!/usr/bin/env bash
# rust-lint job body: rustfmt, clippy with -D warnings (default features, then the server with `vault` and with `test-clock`, then `sunnycloud-http-api` with `test-clock`, then `decoder-runner` with `test-freeze`, then `mobile_backup` and `mobile_vault` with `uniffi`), then the
# offline sqlx data check.
# Needs DATABASE_URL (an empty PostgreSQL 18 database), sqlx-cli 0.9 (scripts/ci/install-tools.sh sqlx-cli) and the pinned toolchain.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tag="[rust-lint]"
: "${DATABASE_URL:?DATABASE_URL must point at an empty PostgreSQL 18 database}"

cd "$repo_root/src"
echo "$tag step 1/9: cargo fmt --check"
cargo fmt --all --check

echo "$tag step 2/9: cargo clippy --workspace --all-targets --locked -- -D warnings"
cargo clippy --workspace --all-targets --locked -- -D warnings

# The vault service (v1.2) is linked only with this feature, so the default-feature pass above never lints it.
echo "$tag step 3/9: cargo clippy -p sunnycloud-server --all-targets --locked --features vault -- -D warnings"
cargo clippy -p sunnycloud-server --all-targets --locked --features vault -- -D warnings
echo "$tag step 4/9: cargo clippy -p sunnycloud-server --all-targets --locked --features test-clock -- -D warnings"
cargo clippy -p sunnycloud-server --all-targets --locked --features test-clock -- -D warnings
# The http api's own tests of the test-clock code (the worker hold, its IT harness branch) only build with the feature
# on that crate: the server pass above compiles the library with it, never these tests.
echo "$tag step 5/9: cargo clippy -p sunnycloud-http-api --all-targets --locked --features test-clock -- -D warnings"
cargo clippy -p sunnycloud-http-api --all-targets --locked --features test-clock -- -D warnings

# The test-stubs image builds the runner and the stub binary (decoder-test-stub) with this feature only (AZ-3865).
echo "$tag step 6/9: cargo clippy -p decoder-runner --all-targets --locked --features test-freeze -- -D warnings"
cargo clippy -p decoder-runner --all-targets --locked --features test-freeze -- -D warnings

phone_crates=(-p mobile_backup -p mobile_vault --features "mobile_backup/uniffi,mobile_vault/uniffi")
echo "$tag step 7/9: cargo clippy ${phone_crates[*]} --all-targets --locked -- -D warnings"
cargo clippy "${phone_crates[@]}" --all-targets --locked -- -D warnings

echo "$tag step 8/9: create the application roles, apply migrations to the PG 18 service (input of the offline data check)"
"$repo_root/scripts/ci/ensure-db-roles.sh"
sqlx migrate run --source migrations

echo "$tag step 9/9: offline query data is current"
"$repo_root/scripts/ci/check-sqlx-prepare.sh"

echo "$tag OK"
