#!/usr/bin/env bash
# usage: test-changed.sh [--list] [NEXTEST ARG...]
# Runs only the Rust tests that a change can break: those of the changed components and of every component that depends
# on them. The change is everything since the branch left origin/dev, uncommitted and new files included. CI still
# runs every test. A change of the workspace itself (Cargo.toml, Cargo.lock, toolchain, migrations, test settings) runs all.
# A test that reads a file of a component it does not depend on is not found here; CI runs it.
# --list   prints the components and runs nothing
# BASE     the branch to compare with (default origin/dev)
# DATABASE_URL   the test database, as for the full run
set -euo pipefail

tag="[test-changed]"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root"
list=0
if [ "${1:-}" = --list ]; then list=1; shift; fi
base="$(git merge-base "${BASE:-origin/dev}" HEAD)"
changed="$({ git diff --name-only "$base"; git ls-files --others --exclude-standard; } | sort -u)"

cd src
filter="$(cargo metadata --no-deps --locked --format-version 1 | CHANGED="$changed" python3 -I -c '
import json, os, sys
root = os.path.dirname(os.getcwd())
folders = {os.path.relpath(os.path.dirname(p["manifest_path"]), root) + "/": p["name"] for p in json.load(sys.stdin)["packages"]}
whole = ("src/Cargo.toml", "src/Cargo.lock", "src/rust-toolchain.toml", "src/migrations/", "src/.config/", "src/.cargo/")
names = set()
for path in os.environ["CHANGED"].splitlines():
    if path.startswith(whole):
        print("all()")
        sys.exit()
    owner = max((f for f in folders if path.startswith(f)), key=len, default=None)
    if owner:
        names.add(folders[owner])
print(" + ".join(f"rdeps(={n})" for n in sorted(names)))
')"
[ -n "$filter" ] || { echo "$tag no Rust component changed since ${base:0:8}: nothing to run"; exit 0; }
echo "$tag tests of: $filter"
[ "$list" -eq 0 ] || exit 0
# The whole workspace is named, so the libraries keep the same features and are not compiled a second time.
exec cargo nextest run --workspace --locked --no-fail-fast -E "$filter" "$@"
