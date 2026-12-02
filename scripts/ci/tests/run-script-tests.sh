#!/usr/bin/env bash
# Runs the two tests of CI gate scripts that stay (owner decision 2026-12-02: no other CI-script tests): the dated-ignore
# logic of audit.sh and the append-only guard of check-audit-sql.sh. Neither needs a database, Docker or cargo
# (the supply-chain job runs this).
set -euo pipefail

tests_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
for test in test-audit test-check-audit-sql; do
  echo "[run-script-tests] === $test"
  "$tests_dir/$test.sh"
done
echo "[run-script-tests] OK"
