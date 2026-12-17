#!/usr/bin/env bash
# v1.0 and v1.1 link no vault code (E-27/c18, AZ-4002 AC-4; E-28/c03, AZ-3975 AC-5; ADR-016, module-layout exception
# 6): lists the crates `mobile_backup` links in the Android build of every ABI and in both iOS libraries (feature
# `uniffi`, normal and build edges, the release configuration of the build scripts) and fails when `vault-core` is
# among them. It also fails when the list lacks `sync-core`, so an empty or wrong listing cannot pass, and when the library
# of the v1.2 app (`mobile_vault`, AZ-4025) lacks `vault-core`, so this check is known to see it.
# usage: mobile-check-no-vault.sh
# SRC_DIR overrides the workspace directory (the seeded-failure test adds the dependency in a copy).
set -euo pipefail

tag="[mobile-check-no-vault]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"
cd "$cargo_dir"
found=0
targets=()
for entry in "${ABI_TABLE[@]}"; do
  IFS=: read -r _ target _ <<<"$entry"
  targets+=("$target")
done
for target in "${targets[@]}" "${IOS_TARGETS[@]}"; do
  echo "$tag cargo tree --target $target "
  tree="$(cargo tree --locked -p mobile_backup --features uniffi --target "$target" --edges normal,build --prefix none)"
  echo "$tag $target links $(echo "$tree" | awk '{print $1}' | sort -u | wc -l) crates"
  echo "$tree" | awk '$1=="sync-core"{ok=1} END{exit !ok}' || fail "$target: sync-core is not in the linked crates"
  if echo "$tree" | awk '$1=="vault-core"{hit=1} END{exit !hit}'; then
    echo "$tag $target links vault-core:" >&2
    echo "$tree" | grep -n 'vault-core' >&2
    found=1
  fi
done
vault_tree="$(cargo tree --locked -p mobile_vault --features uniffi --target "${targets[0]}" --edges normal,build --prefix none)"
echo "$vault_tree" | awk '$1=="vault-core"{hit=1} END{exit !hit}' || fail "the library of the v1.2 app lacks vault-core"
[ "$found" -eq 0 ] || fail "vault-core is linked into a phone build (ADR-016: not before v1.2)"
echo "$tag OK: vault-core is not linked for any Android ABI or iOS target"
