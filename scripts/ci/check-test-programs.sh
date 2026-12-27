#!/usr/bin/env bash
# usage: check-test-programs.sh
# The integration tests of a component are one program (`tests/all.rs`, `autotests = false`), so Cargo does not find a
# new test file by itself: without a `mod` line it would never run. Fails when a file or folder that Cargo would
# have run as its own program is neither listed in `tests/all.rs` nor has its own `[[test]]` entry.
# WORKSPACE_DIR  default src
# Exit 0 pass, 1 a test file that never runs, 2 nothing to check.
set -euo pipefail

tag="[check-test-programs]"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
workspace_dir="${WORKSPACE_DIR:-$repo_root/src}"
checked=0 missing=0
while IFS= read -r all; do
  tests_dir="$(dirname "$all")"
  manifest="$(dirname "$tests_dir")/Cargo.toml"
  checked=$((checked + 1))
  for file in "$tests_dir"/*.rs "$tests_dir"/*/main.rs; do
    [ -e "$file" ] && [ "$file" != "$all" ] || continue
    relative="${file#"$tests_dir"/}"
    name="${relative%/main.rs}"
    name="${name%.rs}"
    if ! grep -qE "^mod $name;" "$all" && ! grep -qxFe "path = \"tests/$relative\"" -e "name = \"$name\"" "$manifest"; then
      echo "$tag ${file#"$repo_root"/} never runs: add \`mod $name;\` to ${all#"$repo_root"/}" >&2
      missing=$((missing + 1))
    fi
  done
done < <(find "$workspace_dir" \( -name target -o -name node_modules \) -prune -o -path '*/tests/all.rs' -print)
[ "$checked" -gt 0 ] || { echo "$tag no tests/all.rs under $workspace_dir" >&2; exit 2; }
[ "$missing" -eq 0 ] || exit 1
echo "$tag OK: every test file of $checked components runs"
