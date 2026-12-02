#!/usr/bin/env bash
# AZ-4444 AC: the real release Caddyfile passes check-caddyfile.sh through deploy-tests.sh, and a seeded copy of it (HTTP/3
# switched on) fails, naming the check and the property. Needs docker (the images job has it); the seeded copy lives in a
# temp directory only.
set -euo pipefail

ci_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
repo_root="$(cd "$ci_dir/../.." && pwd)"
tag="[test-deploy-tests-real]"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "$tag the real Caddyfile passes"
"$ci_dir/deploy-tests.sh" check-caddyfile.sh

sed 's/protocols h1 h2$/protocols h1 h2 h3/' "$repo_root/deploy/compose/Caddyfile" > "$work/Caddyfile"
if cmp -s "$work/Caddyfile" "$repo_root/deploy/compose/Caddyfile"; then echo "$tag FAILED: the seeding changed nothing" >&2; exit 1; fi

echo "$tag the seeded copy fails"
set +e
CADDYFILE="$work/Caddyfile" "$ci_dir/deploy-tests.sh" check-caddyfile.sh >"$work/out" 2>&1
rc=$?
set -e
cat "$work/out"
[ "$rc" -ne 0 ] || { echo "$tag FAILED: the seeded Caddyfile passed" >&2; exit 1; }
grep -F 'FAILED: check-caddyfile.sh' "$work/out" >/dev/null || { echo "$tag FAILED: the failing check is not named" >&2; exit 1; }
grep -E '^FAIL .*h3' "$work/out" >/dev/null || { echo "$tag FAILED: the seeded property (no h3) is not reported" >&2; exit 1; }
echo "$tag OK"
