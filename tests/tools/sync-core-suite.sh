#!/usr/bin/env bash
# The sync core's real-server suite (AZ-3971): the `#[ignore]` cases of src/sync-core/tests/real_stack, each in
# its own process, inside a throwaway container on the stack's client-net and ctl-net (as the consumer sits), with
# Caddy's root certificate and the run's ctl token mounted. Needs a stack kept up by
#   tests/run.sh --profile core --keep
# usage: tests/tools/sync-core-suite.sh [CASE...]   no CASE: every case, in the order below, into a new report;
#        named cases add their rows to e2e-results/sync-core/report.csv
#   SYNC_SUITE_TARGET_DIR   cargo target directory (default src/target)
#   SYNC_SUITE_KEEP_DATA=1  keep DS-09 (5 GiB, e2e-results/data/sync-core) for the next run; deleted otherwise
#   SYNC_SUITE_CASE_TIMEOUT seconds per case (default 1800)
# Results in e2e-results/sync-core/ (never committed): report.csv, not-run.csv, measurements.jsonl, <case>.log,
# <case>-proxy.jsonl, <case>.out. Exit 0 when no case failed; NOT-RUN rows are not failures and never passes.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RESULTS="$ROOT/e2e-results"
SUITE="$RESULTS/sync-core"
STATE_FILE="$RESULTS/.stack-state"
PROJECT="sunnycloud-e2e"
CTL_PORT="${E2E_CTL_PORT:-8088}"
# The consumer's image is part of every stack (python:3.13-slim by digest, the same Debian userland as a client).
RUNNER_IMAGE="sunnycloud-e2e-consumer:local"
LABEL="sunnycloud-suite=sync-core"
CASE_TIMEOUT="${SYNC_SUITE_CASE_TIMEOUT:-1800}"
# prepare_ds_09 writes DS-09 once (a named large case without it gets it first). ST-13-2 runs last: its
# whole-run check reads what every other case of the run wrote.
CASES=(
  prepare_ds_09
  large::it_13_3_a_5_gib_upload_is_published_with_the_local_hash
  large::it_13_5_a_reset_download_resumes_at_a_verified_boundary
  large::it_13_18_memory_stays_bounded_during_a_5_gib_upload
  large::it_13_18_cancel_ends_three_uploads_within_a_second
  tree::it_13_6_base_revisions_give_typed_outcomes_with_two_clients
  tree::it_13_6_a_stale_delete_names_the_current_revision
  batch::it_13_7_killed_batches_replay_to_300_files_without_duplicates
  tree::it_13_14_listings_carry_hashes_and_lookups_go_in_chunks_of_1000
  recovery::it_13_16_a_lost_commit_answer_heals_to_one_revision
  recovery::it_13_12_a_poll_across_a_restore_is_told_to_resync_and_reads_the_head_first
  sweep::st_13_2_every_operation_takes_the_request_path_and_no_token_leaks
)

log() { printf '[sync-core-suite %s] %s\n' "$(date +%T)" "$*"; }
die() { printf '[sync-core-suite %s] ERROR: %s\n' "$(date +%T)" "$*" >&2; exit 1; }

# shellcheck disable=SC2329 # run by the EXIT trap
remove_suite_containers() {
  local leftover
  leftover="$(docker ps --all --quiet --filter "label=$LABEL")"
  if [[ -n "$leftover" ]]; then
    log "removing the suite's containers: $leftover"
    # shellcheck disable=SC2086 # ids are hex words
    docker rm --force $leftover >/dev/null
  fi
}

[[ -f "$STATE_FILE" ]] || die "no stack is up; start one with: tests/run.sh --profile core --keep"
# shellcheck source=/dev/null
source "$STATE_FILE"
[[ -s "$E2E_SECRETS_DIR/ctl_token" && -s "$RESULTS/certs/root.pem" ]] || die "the kept stack has no ctl token or root certificate"
for tool in cargo docker python3; do command -v "$tool" >/dev/null || die "$tool is required on the host"; done
gateway="$(docker network inspect -f '{{(index .IPAM.Config 0).Gateway}}' "${PROJECT}_ctl-net")"
trap remove_suite_containers EXIT

log "building the suite (cargo test --no-run, test target real_stack)"
binary="$(cd "$ROOT/src" && CARGO_TARGET_DIR="${SYNC_SUITE_TARGET_DIR:-$ROOT/src/target}" cargo test --locked -p sync-core \
  --test real_stack --no-run --message-format=json </dev/null \
  | python3 -c 'import json, sys
for line in sys.stdin:
    try:
        message = json.loads(line)
    except ValueError:
        continue
    if message.get("reason") == "compiler-artifact" and message.get("target", {}).get("name") == "real_stack" and message.get("executable"):
        print(message["executable"])')"
[[ -x "$binary" ]] || die "the real_stack test binary was not built"
log "suite binary: $binary"

selected=("$@")
if [[ ${#selected[@]} -eq 0 ]]; then
  # A whole run starts a new report; named cases add their rows to the last one.
  rm -rf "$SUITE"
  selected=("${CASES[@]}")
elif [[ " ${selected[*]} " == *" large::"* && " ${selected[*]} " != *" prepare_ds_09 "* ]]; then
  log "a large case reads DS-09: prepare_ds_09 runs first"
  selected=(prepare_ds_09 "${selected[@]}")
fi
mkdir -p "$SUITE"
report="$SUITE/report.csv"
report_rows() { if [[ -f "$report" ]]; then wc -l <"$report"; else echo 0; fi; }
failed=0
for case in "${selected[@]}"; do
  rows_before="$(report_rows)"
  name="sunnycloud-e2e-sync-suite-$$-${case##*::}"
  name="${name:0:120}"
  out="$SUITE/${case##*::}.out"
  log "case $case"
  docker create --name "$name" --label "$LABEL" --network "${PROJECT}_client-net" \
    --user "$(id -u):$(id -g)" --read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges:true \
    -v "$binary:/suite/real_stack:ro" -v "$RESULTS:/results" -v "$RESULTS/certs/root.pem:/certs/root.pem:ro" \
    -v "$E2E_SECRETS_DIR/ctl_token:/run/ctl_token:ro" \
    -e E2E_BASE_URL=https://sunnycloud.test -e E2E_IDP_URL=http://idp.test:9000 \
    -e "E2E_CTL_URL=http://$gateway:$CTL_PORT" -e E2E_CTL_TOKEN_FILE=/run/ctl_token -e E2E_ROOT_CA=/certs/root.pem \
    -e E2E_RESULTS_DIR=/results -e RUST_BACKTRACE=1 \
    --entrypoint /suite/real_stack "$RUNNER_IMAGE" --ignored --exact "$case" --nocapture --test-threads 1 >/dev/null
  docker network connect "${PROJECT}_ctl-net" "$name"
  rc=0
  timeout "$CASE_TIMEOUT" docker start --attach "$name" >"$out" 2>&1 </dev/null || rc=$?
  docker rm --force "$name" >/dev/null
  grep -E '^test |^\[|panicked|NOT-RUN' "$out" || true
  if [[ "$rc" -ne 0 ]]; then
    failed=1
    log "case $case FAILED (exit $rc; output in $out)"
    # Only the rows this case added count: a rerun appends to the rows of an earlier run.
    if [[ "$case" != prepare_ds_09 ]] && ! { [[ -f "$report" ]] && tail -n "+$((rows_before + 1))" "$report" | grep -qF ",${case##*::},"; }; then
      # No row of its own: the case died before it could write one (setup, timeout).
      [[ -f "$report" ]] || echo "Test ID,Test Name,Execution Time (ms),Result,Error Message" >"$report"
      echo "?,${case##*::},0,FAIL,exit $rc before the case wrote its row; see ${case##*::}.out" >>"$report"
    fi
    [[ "$case" == prepare_ds_09 ]] && die "DS-09 could not be prepared"
  fi
done

if [[ "${SYNC_SUITE_KEEP_DATA:-0}" != 1 ]]; then
  log "deleting DS-09 ($RESULTS/data/sync-core)"
  rm -rf "$RESULTS/data/sync-core"
fi
pass=0 fail=0 not_run=0
if [[ -f "$report" ]]; then
  log "report ($report):"
  cat "$report"
  pass="$(grep -c ',PASS,' "$report" || true)"
  fail="$(grep -c ',FAIL,' "$report" || true)"
else
  log "no report rows"
fi
if [[ -f "$SUITE/not-run.csv" ]]; then
  log "not run ($SUITE/not-run.csv):"
  cat "$SUITE/not-run.csv"
  not_run="$(($(wc -l <"$SUITE/not-run.csv") - 1))"
fi
log "PASS=$pass FAIL=$fail NOT-RUN legs=$not_run"
exit "$failed"
