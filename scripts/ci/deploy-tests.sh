#!/usr/bin/env bash
# usage: deploy-tests.sh [CHECK...]
# Runs the deploy guards of deploy/tests that need no built image, in order, and stops at the first failure naming it:
#   lint.sh               FROM digests (it sources from-digests.sh), --locked cargo steps, health checks (docker compose, python3)
#   check-from-digests.sh the FROM-digest check accepts a pinned build-argument base and rejects an unpinned FROM (AZ-4430)
#   check-caddyfile.sh    the release Caddyfile in the pinned Caddy image, its adapted JSON, the CSP copies of csp.txt
#                         (AZ-4021, AZ-4435; needs docker, which pulls the image named by digest in tests/compose.test.yml)
#   check-release-compose.sh deploy/compose.yml parses and keeps the Caddy alias, no api extra_hosts, the fixed subnets, pinned images (AZ-4447)
# With arguments, runs only those checks (file names under the checks directory). DEPLOY_TESTS_DIR overrides the directory
# (the test uses fakes); CADDYFILE is passed through to check-caddyfile.sh (a seeded copy must fail it).
set -euo pipefail

tag="[deploy-tests]"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
dir="${DEPLOY_TESTS_DIR:-$repo_root/deploy/tests}"

checks=("$@")
if [ "${#checks[@]}" -eq 0 ]; then checks=(lint.sh check-from-digests.sh check-caddyfile.sh check-release-compose.sh); fi

for check in "${checks[@]}"; do
  echo "$tag === $check"
  if ! bash "$dir/$check" </dev/null; then
    echo "$tag FAILED: $check" >&2
    exit 1
  fi
done
echo "$tag OK: ${checks[*]}"
