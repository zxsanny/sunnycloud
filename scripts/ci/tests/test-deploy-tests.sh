#!/usr/bin/env bash
# deploy-tests.sh over fake checks (no docker): all passing runs the five in order; a failing check stops the run, is
# named, and keeps later checks from running; a named subset runs only those. Seeds its files in a temp directory only.
set -euo pipefail

ci_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tag="[test-deploy-tests]"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

fail() { echo "$tag FAILED: $*" >&2; exit 1; }

# fake NAME EXIT: a check that records its run in $work/ran and exits EXIT
fake() {
  printf '#!/usr/bin/env bash\necho "%s" >> "%s/ran"\nexit %s\n' "$1" "$work" "$2" > "$work/$1"
}

# run NAME WANT_EXIT RAN PATTERN... -- CHECK...: RAN is the space-joined list of checks that must have run, in order
run() {
  local name="$1" want="$2" ran="$3" rc pattern
  shift 3
  local patterns=()
  while [ "$1" != -- ]; do patterns+=("$1"); shift; done
  shift
  : > "$work/ran"
  set +e
  DEPLOY_TESTS_DIR="$work" "$ci_dir/deploy-tests.sh" "$@" >"$work/$name.out" 2>&1
  rc=$?
  set -e
  cat "$work/$name.out"
  [ "$rc" -eq "$want" ] || fail "$name: expected exit $want, got $rc"
  [ "$(tr '\n' ' ' < "$work/ran" | sed 's/ $//')" = "$ran" ] || fail "$name: ran '$(tr '\n' ' ' < "$work/ran")', wanted '$ran'"
  for pattern in "${patterns[@]}"; do
    grep -F -- "$pattern" "$work/$name.out" >/dev/null || fail "$name: output lacks '$pattern'"
  done
  echo "$tag $name: exit $rc as expected"
}

fake lint.sh 0
fake check-from-digests.sh 0
fake check-caddyfile.sh 0
fake check-release-compose.sh 0
fake check-rig-bundle.sh 0
run all-pass 0 "lint.sh check-from-digests.sh check-caddyfile.sh check-release-compose.sh check-rig-bundle.sh" "OK: lint.sh check-from-digests.sh check-caddyfile.sh check-release-compose.sh check-rig-bundle.sh" --
run subset 0 "check-caddyfile.sh" "=== check-caddyfile.sh" -- check-caddyfile.sh

fake check-from-digests.sh 1
run middle-fails 1 "lint.sh check-from-digests.sh" "FAILED: check-from-digests.sh" --

fake check-from-digests.sh 0
fake lint.sh 3
run first-fails 1 "lint.sh" "FAILED: lint.sh" --

fake lint.sh 0
fake check-caddyfile.sh 1
run caddyfile-fails 1 "lint.sh check-from-digests.sh check-caddyfile.sh" "FAILED: check-caddyfile.sh" --

fake check-caddyfile.sh 0
fake check-release-compose.sh 1
run release-compose-fails 1 "lint.sh check-from-digests.sh check-caddyfile.sh check-release-compose.sh" "FAILED: check-release-compose.sh" --

fake check-release-compose.sh 0
fake check-rig-bundle.sh 1
run last-fails 1 "lint.sh check-from-digests.sh check-caddyfile.sh check-release-compose.sh check-rig-bundle.sh" "FAILED: check-rig-bundle.sh" --
echo "$tag OK"
