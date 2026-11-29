#!/usr/bin/env bash
# Entry command of the `browsers` container (tests/compose.test.yml, profile `web`; started by tests/run.sh): the web
# app's Playwright suites with the given arguments, then the Safari runner, which appends its rows to the same report
# (NOT-RUN(HW-DEVICE) here: Safari runs only through safaridriver on a Mac). Exit 0 only when nothing failed.
set -uo pipefail

cd /web || exit 1
mkdir -p "$HOME"
rc=0
node node_modules/@playwright/test/cli.js test --config playwright.config.ts "$@" </dev/null || rc=$?
safari_rc=0
node tests/e2e/safari/run-safari.mjs --append --results "$E2E_RESULTS_DIR" </dev/null || safari_rc=$?
if (( safari_rc != 0 )); then
  printf '[web] the Safari runner exited %s\n' "$safari_rc" >&2
  (( rc == 0 )) && rc=$safari_rc
fi
exit "$rc"
