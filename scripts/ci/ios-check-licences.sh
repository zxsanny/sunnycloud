#!/usr/bin/env bash
# The iOS library links only allowlisted licences, so no GPL crate (E-28/c03, AZ-3975 AC-4; ADR-011): `cargo deny
# check licenses` with src/deny.toml over the graph of both iOS libraries (feature `uniffi`, no dev-dependencies).
# Runs on any host. Needs cargo-deny (scripts/ci/install-tools.sh cargo-deny).
# usage: ios-check-licences.sh
# SRC_DIR overrides the workspace directory (the seeded-failure test adds a GPL dependency in a copy).
set -euo pipefail

tag="[ios-check-licences]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"
# cargo-deny takes one --target per run.
for target in "${IOS_TARGETS[@]}"; do
  echo "$tag cargo deny check licenses ($target)"
  cargo deny --manifest-path "$cargo_dir/mobile_backup/Cargo.toml" --config "$src_dir/deny.toml" \
    --target "$target" --features uniffi --exclude-dev check licenses
done
echo "$tag OK: the licences of the iOS library's crates are on the allowlist"
