#!/usr/bin/env bash
# Entry command of the black-box harness. See tests/README.md.
#   tests/run.sh --profile <core|h2|web|desktop|android-emu> [--keep] [--image <30|33|34>]
#   tests/run.sh reset      restore the database volume to the golden snapshot (stack kept with --keep)
#   tests/run.sh down       tear down a stack left up by --keep
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
COMPOSE_FILE="$ROOT/tests/compose.test.yml"
H2_COMPOSE_FILE="$ROOT/tests/compose.h2.yml"
RESULTS="$ROOT/e2e-results"
STATE_FILE="$RESULTS/.stack-state"
# A second stack on one machine (another worktree) takes a name of its own and a free /24: E2E_STACK=vault E2E_PROXY_NET=172.29.12
export E2E_STACK="${E2E_STACK:-}" E2E_PROXY_NET="${E2E_PROXY_NET:-172.29.11}"
PROJECT="sunnycloud-e2e${E2E_STACK:+-$E2E_STACK}"
PGDATA_VOLUME="${PROJECT}_pgdata"
GOLDEN_VOLUME="${PROJECT}-pgdata-golden"
BLOBS_VOLUME="${PROJECT}_blobs"
GOLDEN_BLOBS_VOLUME="${PROJECT}-blobs-golden"
CONSUMER_IMAGE="sunnycloud-e2e-consumer:local${E2E_STACK:+-$E2E_STACK}"
CTL_PORT="${E2E_CTL_PORT:-8088}"
READY_TIMEOUT_SECONDS=120
RESET_BUDGET_SECONDS="${E2E_RESET_BUDGET_SECONDS:-60}"
KNOWN_PROFILES="core h2 web desktop android-emu"
SERVICES_YET="core h2 web android-emu"
# The harness profile of the stack that is up: `core`, `h2` (the core services with compose.h2.yml merged over them) or
# `web` (the core services plus the `browsers` container, which runs the web app's Playwright suites instead of pytest)
# or `android-emu` (the core services plus the `android-emulator` container, which runs tests/consumer/android).
# Written to the state file at start, so reset, rerun, down and the e2e-ctl stub use the same compose files.
HARNESS_PROFILE="core"

log() { printf '[run.sh %s] %s\n' "$(date +%T)" "$*"; }
die() { printf '[run.sh %s] ERROR: %s\n' "$(date +%T)" "$*" >&2; exit 1; }

usage() {
  cat <<USAGE
usage: tests/run.sh --profile <name> [--keep] [--image <30|33|34>]
       tests/run.sh reset
       tests/run.sh rerun <pytest arguments>
       tests/run.sh down
       tests/run.sh --help

profiles: ${KNOWN_PROFILES// /, }
  core   starts the database, the system under test (Caddy, api, worker, decoders), the mock identity provider and the
         consumer, runs the harness self-tests and the stack checks
  h2     the core stack with the worker-suite timings of harness H2 (tests/compose.h2.yml: job lease 6 s, claim poll
         100 ms, status 1 s, decoder silence 1 s, cancel grace 500 ms, photo timeout 5 s, shutdown grace 3 s)
  web    the core stack plus the browsers container (Playwright 1.65.0): the web app's suites (src/web/tests/e2e) in
         Chromium and Firefox (WebKit for the inline checks), then the Safari runner (NOT-RUN(HW-DEVICE) off a Mac)
  android-emu  the core stack plus a virtual Android phone (KVM; --image: API 30, 33 or 34, default 34) with the release
         app, driven through adb: tests/consumer/android. Needs ANDROID_HOME with the emulator and the image
  the others have no services yet and refuse to run ("not available yet"): they never report a pass

  --keep   leave the stack up after the run (needed for 'reset'); remove it with 'down'
  rerun    rebuild the consumer image and run pytest with the given arguments against the kept stack (no start, no teardown)
  reset    stop api, worker and the database, restore the database and blob volumes from the golden snapshot taken after 'up', start them (< ${RESET_BUDGET_SECONDS} s)
  down     tear down the stack, the ctl stub and the generated secrets

environment: E2E_PYTEST_ARGS narrows the consumer run (e.g. "suites/media"); E2E_PLAYWRIGHT_ARGS narrows the web run (e.g. "--project=chromium smoke"); E2E_ANDROID_ARGS narrows the android-emu run (e.g. "android/test_app.py"); E2E_API_VARIANT=release runs the release api image (with E2E_PYTEST_ARGS="suites/http_api"), E2E_API_VARIANT=vault the api image and web page of v1.2 (with E2E_PLAYWRIGHT_ARGS="vault-pipeline"); E2E_STACK and E2E_PROXY_NET name a second stack beside one that is up; E2E_KEEP_ON_FAILURE=1 leaves the stack up when the run fails (read the logs, then 'down'); SEED_FAIL=1 adds one failing self-test (proves that a FAIL fails the run); E2E_CTL_PORT (default 8088)
results: e2e-results/report.csv, metrics.json, not-run.csv, ctl-audit.log
USAGE
}

# The api image of the stack: `test` (feature test-clock, the default), `vault` (the same with the vault of v1.2: server
# and web page) or `release` (no feature; the suites that move the test clock cannot run on it, so narrow the run with
# E2E_PYTEST_ARGS, e.g. "suites/http_api").
E2E_API_VARIANT="${E2E_API_VARIANT:-test}"
case "$E2E_API_VARIANT" in
  test) export E2E_API_FEATURES=test-clock E2E_API_TEST_CLOCK=true ;;
  vault) export E2E_API_FEATURES=test-clock,vault E2E_API_TEST_CLOCK=true ;;
  release) export E2E_API_FEATURES="" E2E_API_TEST_CLOCK=false ;;
  *) printf 'E2E_API_VARIANT is test, vault or release, not %s\n' "$E2E_API_VARIANT" >&2; exit 2 ;;
esac
export E2E_API_VARIANT
export E2E_ANDROID_IMAGE="${E2E_ANDROID_IMAGE:-34}"

compose_files() { # the -f arguments of the harness profile
  printf -- '-f\n%s\n' "$COMPOSE_FILE"
  if [[ "$HARNESS_PROFILE" == h2 ]]; then printf -- '-f\n%s\n' "$H2_COMPOSE_FILE"; fi
}

dc() { # h2 also enables compose profiles `fd` (the fake decoder services) and `pair2` (the second supervisor pair), so
  # build and down reach them; `up` names its services, so neither starts with the stack
  local files=() line profiles=(--profile core)
  while IFS= read -r line; do files+=("$line"); done < <(compose_files)
  if [[ "$HARNESS_PROFILE" == h2 ]]; then profiles+=(--profile fd --profile pair2); fi
  if [[ "$HARNESS_PROFILE" == web ]]; then profiles+=(--profile web); fi
  if [[ "$HARNESS_PROFILE" == android-emu ]]; then profiles+=(--profile android); fi
  docker compose -p "$PROJECT" "${files[@]}" "${profiles[@]}" "$@"
}

load_state() {
  [[ -f "$STATE_FILE" ]] || die "no stack is up (no $STATE_FILE); start one with: tests/run.sh --profile core --keep"
  # shellcheck source=/dev/null
  source "$STATE_FILE"
  export E2E_SECRETS_DIR
  HARNESS_PROFILE="${E2E_HARNESS_PROFILE:-core}"
}

db_container() { dc ps -a -q db; }

wait_db_healthy() {
  local deadline=$((SECONDS + READY_TIMEOUT_SECONDS)) status
  while true; do
    status="$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}no-healthcheck{{end}}' "$(db_container)")"
    log "db health: $status"
    [[ "$status" == "healthy" ]] && return 0
    (( SECONDS < deadline )) || die "db not healthy after ${READY_TIMEOUT_SECONDS} s (last status: $status)"
    sleep 2
  done
}

copy_volume() { # copy_volume <from> <to>: replace the contents of <to> with <from>
  local image
  image="$(docker inspect -f '{{.Config.Image}}' "$(db_container)")"
  log "copying volume $1 -> $2 (helper: $image)"
  docker run --rm -v "$1:/from:ro" -v "$2:/to" "$image" sh -c 'set -eu; find /to -mindepth 1 -delete; cp -a /from/. /to/'
}

# The blob volume is part of the snapshot: its `.epoch` marker is written by the first api start, and the api refuses a
# database whose epoch is below it (a restore without `admin epoch-bump`), so the two must go back together.
take_golden_snapshot() {
  log "golden snapshot: stopping db for a consistent copy"
  dc stop -t 30 db
  copy_volume "$PGDATA_VOLUME" "$GOLDEN_VOLUME"
  copy_volume "$BLOBS_VOLUME" "$GOLDEN_BLOBS_VOLUME"
  dc start db
  wait_db_healthy
}

cmd_reset() {
  load_state
  local started=$SECONDS elapsed
  log "reset: restoring $PGDATA_VOLUME from $GOLDEN_VOLUME and $BLOBS_VOLUME from $GOLDEN_BLOBS_VOLUME"
  dc stop -t 30 api worker db
  copy_volume "$GOLDEN_VOLUME" "$PGDATA_VOLUME"
  copy_volume "$GOLDEN_BLOBS_VOLUME" "$BLOBS_VOLUME"
  dc start db
  wait_db_healthy
  dc start api worker
  elapsed=$((SECONDS - started))
  log "reset finished in ${elapsed} s (budget ${RESET_BUDGET_SECONDS} s)"
  (( elapsed < RESET_BUDGET_SECONDS )) || die "reset took ${elapsed} s, budget is ${RESET_BUDGET_SECONDS} s"
}

teardown() {
  if [[ -f "$STATE_FILE" ]]; then
    # shellcheck source=/dev/null
    source "$STATE_FILE"
    export E2E_SECRETS_DIR
    HARNESS_PROFILE="${E2E_HARNESS_PROFILE:-core}"
  else
    log "teardown: no state file, nothing to remove"
    return 0
  fi
  if [[ -n "${E2E_CTL_PID:-}" ]] && grep -qs e2e_ctl.py "/proc/$E2E_CTL_PID/cmdline"; then
    log "teardown: stopping e2e-ctl stub (pid $E2E_CTL_PID)"
    kill "$E2E_CTL_PID" || log "WARN: could not stop e2e-ctl stub $E2E_CTL_PID"
  fi
  log "teardown: removing containers, networks and volumes of project $PROJECT"
  dc down --volumes --remove-orphans || log "WARN: compose down failed"
  local golden
  for golden in "$GOLDEN_VOLUME" "$GOLDEN_BLOBS_VOLUME"; do
    if docker volume ls -q | grep -Fxq "$golden"; then
      docker volume rm "$golden" || log "WARN: could not remove $golden"
    fi
  done
  log "teardown: deleting generated secrets $E2E_SECRETS_DIR"
  rm -rf "$E2E_SECRETS_DIR"
  rm -f "$STATE_FILE"
}

cmd_down() { teardown; }

# What a rootless engine needs otherwise: it maps its root to the caller and every other id to one that owns nothing
# here, so the containers that write into e2e-results run as 0; and its networks are in a namespace of their own, so the
# e2e-ctl stub starts there (IN_ENGINE_NET), or no container reaches it.
IN_ENGINE_NET=()
set_caller_ids() {
  E2E_UID="$(id -u)"
  E2E_GID="$(id -g)"
  if [[ "$(docker info -f '{{.SecurityOptions}}')" == *name=rootless* ]]; then
    E2E_UID=0 E2E_GID=0
    local child="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/dockerd-rootless/child_pid"
    [[ -r "$child" ]] || die "a rootless Docker engine, but no $child"
    IN_ENGINE_NET=(nsenter -U -n --preserve-credentials -t "$(<"$child")")
  fi
}

# Rebuilds the consumer image and runs pytest (the given arguments) against the kept stack: no stack start, no teardown.
# On a `web` stack it runs the web suites instead, with the given arguments for Playwright.
cmd_rerun() {
  load_state
  set_caller_ids
  export E2E_PROFILE="$HARNESS_PROFILE" E2E_UID E2E_GID
  local gateway db_addr rc=0
  gateway="$(docker network inspect -f '{{(index .IPAM.Config 0).Gateway}}' "${PROJECT}_ctl-net")"
  if [[ "$HARNESS_PROFILE" == web ]]; then
    run_web_suites "$gateway" "$@" || rc=$?
    [[ -f "$RESULTS/report.csv" ]] && cat "$RESULTS/report.csv"
    return "$rc"
  fi
  if [[ "$HARNESS_PROFILE" == android-emu ]]; then
    export_android_env
    dc build android-emulator
    run_android_suites "$gateway" "$@" || rc=$?
    [[ -f "$RESULTS/report.csv" ]] && cat "$RESULTS/report.csv"
    return "$rc"
  fi
  dc build consumer
  db_addr="$(docker inspect -f "{{(index .NetworkSettings.Networks \"${PROJECT}_backend\").IPAddress}}" "$(db_container)")"
  dc rm --force consumer
  dc run --rm --no-deps -T -e "E2E_CTL_URL=http://$gateway:$CTL_PORT" -e "E2E_DB_ADDR=$db_addr" -e "E2E_API_VARIANT=$E2E_API_VARIANT" consumer pytest -v --tb=short -p e2e_report "$@" || rc=$?
  [[ -f "$RESULTS/report.csv" ]] && cat "$RESULTS/report.csv"
  return "$rc"
}

export_root_certificate() { # Caddy's internal CA root: the consumer trusts it (SSL_CERT_FILE) and nothing else
  local out="$RESULTS/certs"
  mkdir -p "$out"
  dc cp caddy:/data/caddy/pki/authorities/local/root.crt "$out/root.pem"
  [[ -s "$out/root.pem" ]] || die "Caddy has not written its root certificate"
  chmod 0644 "$out/root.pem" # the api's uid reads it (SSL_CERT_DIR)
  if [[ "$HARNESS_PROFILE" == web ]]; then # Chromium of the browsers container trusts the key of Caddy's intermediate CA
    dc cp caddy:/data/caddy/pki/authorities/local/intermediate.crt "$out/intermediate.pem"
    [[ -s "$out/intermediate.pem" ]] || die "Caddy has not written its intermediate certificate"
  fi
  log "exported Caddy's root certificate to $out/root.pem"
}

generate_secrets() { # one secrets directory per run; world-readable files because the containers use different uids
  local dir
  dir="$(mktemp -d "${TMPDIR:-/tmp}/sunnycloud-e2e-secrets.XXXXXX")"
  ( umask 022
    openssl rand -hex 24 > "$dir/postgres_password"
    printf 'postgres://sunnycloud_migrator:%s@db:5432/sunnycloud' "$(openssl rand -hex 24)" > "$dir/db_migrator_url"
    printf 'postgres://sunnycloud:%s@db:5432/sunnycloud' "$(openssl rand -hex 24)" > "$dir/db_api_url"
    openssl rand -hex 32 > "$dir/ctl_token"
    openssl rand -out "$dir/master_key" 32
    openssl rand -hex 32 > "$dir/share_grant_key"
    printf %s /run/secrets/master_key > "$dir/master_key_file"
    openssl rand -hex 24 > "$dir/worker_api_token"
    : > "$dir/worker_api_token_next" # empty: absent for the api until a rotation (e2e-ctl process-kill)
    openssl rand -hex 24 > "$dir/provider_oidc_client_secret"
    openssl rand -hex 24 > "$dir/provider_github_client_secret" ) # api variant github-oidc only
  printf '%s' "$dir"
}

# The web suites of profile `web` in the browsers container (src/web/tests/e2e/run-in-container.sh): Playwright with
# the given arguments, then the Safari runner, which reports NOT-RUN(HW-DEVICE) off a Mac. Report in $RESULTS.
run_web_suites() { # run_web_suites <ctl-net gateway> [playwright arguments...]
  local gateway="$1" rc=0
  shift
  rm -f "$RESULTS/report.csv" "$RESULTS/not-run.csv" "$RESULTS/metrics.json"
  mkdir -p "$RESULTS/web"
  dc rm --force browsers
  dc build browsers
  log "running the web suites: Playwright in the browsers container ($*)"
  dc run --rm --no-deps -T -e "E2E_CTL_URL=http://$gateway:$CTL_PORT" browsers "$@" || rc=$?
  log "web suites exit code: $rc"
  return "$rc"
}

# The tests of profile `android-emu` in the android-emulator container (tests/consumer/android/run-in-container.sh): a
# fresh virtual phone for the run, gone with the container.
run_android_suites() { # run_android_suites <ctl-net gateway> [pytest arguments...]
  local gateway="$1" rc=0
  shift
  dc rm --force android-emulator
  log "running the Android tests on a virtual phone, API $E2E_ANDROID_IMAGE ($*)"
  dc run --rm --no-deps -T -e "E2E_CTL_URL=http://$gateway:$CTL_PORT" android-emulator "$@" || rc=$?
  log "Android tests exit code: $rc"
  return "$rc"
}

export_android_env() { # what the android-emulator service needs of the host
  local sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
  [[ -x "$sdk/emulator/emulator" ]] || die "ANDROID_HOME does not name an Android SDK with the emulator"
  [[ -d "$sdk/system-images/android-$E2E_ANDROID_IMAGE/google_apis/x86_64" ]] \
    || die "no system image: sdkmanager 'system-images;android-$E2E_ANDROID_IMAGE;google_apis;x86_64'"
  [[ -w /dev/kvm ]] || die "/dev/kvm is not writable for $(id -un)"
  E2E_ANDROID_SDK="$(realpath "$sdk")"
  E2E_KVM_GID="$(stat -c %g /dev/kvm)"
  export E2E_ANDROID_SDK E2E_KVM_GID
}

# AZ-3950 AC-1, negative half: with Caddy stopped the smoke run must fail (a FAIL row, exit non-zero). Its own report
# goes to $RESULTS/web/no-server; the outcome is one row of the main report. Caddy is started again afterwards.
web_no_server_selftest() { # web_no_server_selftest <ctl-net gateway>
  local gateway="$1" rc=0 out="$RESULTS/web/no-server" verdict=PASS message=""
  rm -rf "$out"
  mkdir -p "$out"
  log "self-test: the smoke run with Caddy stopped must exit non-zero with a FAIL row"
  dc stop caddy
  dc run --rm --no-deps -T -e "E2E_CTL_URL=http://$gateway:$CTL_PORT" -e "E2E_RESULTS_DIR=/results/web/no-server" \
    browsers --project=chromium harness.spec.ts -g "AC-1 smoke" || rc=$?
  dc up -d --wait caddy
  if (( rc == 0 )); then
    verdict=FAIL message="the smoke run passed with Caddy stopped"
  elif ! grep -q ',FAIL,' "$out/report.csv"; then
    verdict=FAIL message="the smoke run exited $rc but wrote no FAIL row"
  fi
  log "self-test with Caddy stopped: exit $rc, $verdict"
  [[ -f "$RESULTS/report.csv" ]] || printf 'Test ID,Test Name,Execution Time (ms),Result,Error Message\n' > "$RESULTS/report.csv"
  printf '%s\n' "tests/run.sh::AC-1 the smoke run fails with Caddy stopped [chromium],AC-1 the smoke run fails with Caddy stopped,0,$verdict,$message" >> "$RESULTS/report.csv"
  [[ "$verdict" == PASS ]]
}

wait_tcp() { # wait_tcp <host> <port>
  local deadline=$((SECONDS + 15))
  until "${IN_ENGINE_NET[@]}" bash -c 'exec 3<>"/dev/tcp/$0/$1"' "$1" "$2" 2>/dev/null; do # fallback probe: refused until the stub listens
    (( SECONDS < deadline )) || die "nothing listens on $1:$2 after 15 s"
    sleep 0.5
  done
}

run_core() {
  local keep="$1" rc=0 gateway db_container_id db_addr
  for tool in docker openssl python3; do command -v "$tool" >/dev/null || die "$tool is required on the host"; done
  [[ ! -f "$STATE_FILE" ]] || die "a stack is already up ($STATE_FILE); run: tests/run.sh down"
  mkdir -p "$RESULTS"
  rm -f "$RESULTS/report.csv" "$RESULTS/metrics.json" "$RESULTS/not-run.csv" "$RESULTS/ctl-audit.log" "$RESULTS/e2e-ctl.log"
  # Caddy's exported root (export_root_certificate) is read by the api too (SSL_CERT_DIR: the doctor's public URL and
  # proxy checks, AZ-4023). The folder exists before `up`, or Docker would create the bind mount's source owned by
  # root; the api runs as another uid, so it follows plain modes instead of the checkout's default ACL (gotcha
  # checkout-default-acl-hides-files-from-other-uids).
  mkdir -p "$RESULTS/certs"
  chmod 0755 "$RESULTS/certs"
  if command -v getfacl >/dev/null && grep -q '^default:' < <(getfacl -p "$RESULTS/certs"); then setfacl -k -b "$RESULTS/certs"; fi

  if [[ "$HARNESS_PROFILE" == android-emu ]]; then
    export_android_env
    "$ROOT/tests/tools/build-android-apks.sh" "$RESULTS/android"
  fi

  log "host unit tests of the e2e-ctl stub"
  ( cd "$ROOT/tests/tools/e2e-ctl" && python3 -B -m unittest -v )

  E2E_SECRETS_DIR="$(generate_secrets)"
  set_caller_ids
  export E2E_SECRETS_DIR E2E_PROFILE="$HARNESS_PROFILE" E2E_UID E2E_GID
  E2E_BUILD_TIMESTAMP="$(git -C "$ROOT" log -1 --format=%ct)"
  E2E_BUILD_DATE="$(date -u -d "@$E2E_BUILD_TIMESTAMP" +%Y%m%d)"
  export E2E_BUILD_TIMESTAMP E2E_BUILD_DATE
  printf 'E2E_SECRETS_DIR=%q\nE2E_HARNESS_PROFILE=%q\n' "$E2E_SECRETS_DIR" "$HARNESS_PROFILE" > "$STATE_FILE"
  log "generated secrets in $E2E_SECRETS_DIR (deleted at teardown)"
  trap 'status=$?; if [[ "${KEEP_STACK:-0}" == 1 || ( "${E2E_KEEP_ON_FAILURE:-0}" == 1 && $status -ne 0 ) ]]; then log "stack kept up; remove with: tests/run.sh down"; else teardown; fi' EXIT

  log "building the images (api and worker test images, decoder, mock identity provider, consumer)"
  dc build api worker decoder-interactive mock-idp consumer
  if [[ "$HARNESS_PROFILE" == android-emu ]]; then dc build android-emulator; fi
  if [[ "$HARNESS_PROFILE" == h2 ]]; then
    log "h2: building the fake decoder FD; its script and record folders are $RESULTS/fd/<lane> (written by uid 10003)"
    dc build fd-interactive
    rm -rf "$RESULTS/fd"
    local lane_dir
    for lane_dir in "$RESULTS/fd/interactive" "$RESULTS/fd/general" "$RESULTS/fd/interactive-b" "$RESULTS/fd/general-b"; do
      mkdir -p "$lane_dir"
      chmod 0777 "$lane_dir"
      # A default ACL on the checkout (other::---) gives new files no access for other uids: FD (uid 10003) could not
      # read the consumer's script, nor the consumer FD's record. The lane folders follow plain modes instead.
      if command -v getfacl >/dev/null && grep -q '^default:' < <(getfacl -p "$lane_dir"); then setfacl -k -b "$lane_dir"; fi
    done
  fi
  # Every profile: the media suites, and the web suites' MP4 control (AZ-3947 AC-2, read at /results/media in the browsers
  # container).
  log "media fixtures for the media suites ($RESULTS/media)"
  command -v ffmpeg >/dev/null && command -v ffprobe >/dev/null || die "ffmpeg and ffprobe are required on the host (media fixtures)"
  python3 -B "$ROOT/tests/tools/gen_media.py" "$RESULTS/media"
  log "starting the database (role init script runs on the empty data directory)"
  dc up -d db
  wait_db_healthy
  dc run --rm --no-deps volumes-init
  log "schema step and key check (one-shot; the golden snapshot holds the result)"
  dc run --rm --no-deps migrate
  dc run --rm --no-deps keycheck
  take_golden_snapshot
  log "starting the system under test: mock identity provider, api, worker, decoders, Caddy"
  dc up -d --wait mock-idp api worker decoder-interactive decoder-general office caddy
  export_root_certificate

  log "creating the consumer container so that the ctl-net gateway exists"
  dc up --no-start consumer
  gateway="$(docker network inspect -f '{{(index .IPAM.Config 0).Gateway}}' "${PROJECT}_ctl-net")"
  log "ctl-net gateway: $gateway"
  log "starting e2e-ctl on $gateway:$CTL_PORT"
  local ctl_files=() line
  while IFS= read -r line; do
    if [[ "$line" == -f ]]; then ctl_files+=(--compose-file); else ctl_files+=("$line"); fi
  done < <(compose_files)
  nohup setsid "${IN_ENGINE_NET[@]}" python3 -B "$ROOT/tests/tools/e2e-ctl/e2e_ctl.py" --bind "$gateway" --port "$CTL_PORT" \
    --token-file "$E2E_SECRETS_DIR/ctl_token" --audit-log "$RESULTS/ctl-audit.log" \
    --project "$PROJECT" "${ctl_files[@]}" --secrets-dir "$E2E_SECRETS_DIR" --reset-script "$ROOT/tests/run.sh" >> "$RESULTS/e2e-ctl.log" 2>&1 &
  printf 'E2E_CTL_PID=%q\n' "$!" >> "$STATE_FILE"
  wait_tcp "$gateway" "$CTL_PORT"
  log "e2e-ctl stub is listening"

  db_container_id="$(db_container)"
  db_addr="$(docker inspect -f "{{(index .NetworkSettings.Networks \"${PROJECT}_backend\").IPAddress}}" "$db_container_id")"
  log "isolation positive control: a container on backend reaches $db_addr:5432"
  docker run --rm --network "${PROJECT}_backend" --entrypoint python "$CONSUMER_IMAGE" \
    -c 'import socket, sys; socket.create_connection((sys.argv[1], 5432), 5).close(); print("positive control: connected")' "$db_addr"

  if [[ "$HARNESS_PROFILE" == web ]]; then
    # E2E_PLAYWRIGHT_ARGS narrows a run (for example "--project=chromium smoke"); empty runs every web suite.
    local playwright_args=()
    read -r -a playwright_args <<< "${E2E_PLAYWRIGHT_ARGS:-}"
    run_web_suites "$gateway" "${playwright_args[@]}" || rc=$?
    web_no_server_selftest "$gateway" || rc=1
  elif [[ "$HARNESS_PROFILE" == android-emu ]]; then
    # E2E_ANDROID_ARGS narrows a run (for example "android/test_app.py -k kills"); empty runs every Android test.
    local android_args=()
    read -r -a android_args <<< "${E2E_ANDROID_ARGS:-}"
    run_android_suites "$gateway" "${android_args[@]}" || rc=$?
  else
    log "running the consumer: pytest -v --tb=short -p e2e_report (SEED_FAIL=${SEED_FAIL:-0})"
    dc rm --force consumer
    # E2E_PYTEST_ARGS narrows a run (for example "suites/media"); empty runs everything.
    # shellcheck disable=SC2086
    dc run --rm --no-deps -T -e "E2E_CTL_URL=http://$gateway:$CTL_PORT" -e "E2E_DB_ADDR=$db_addr" -e "E2E_API_VARIANT=$E2E_API_VARIANT" consumer \
      pytest -v --tb=short -p e2e_report ${E2E_PYTEST_ARGS:-} || rc=$?
    log "consumer exit code: $rc"
  fi

  log "results in $RESULTS:"
  ls -l "$RESULTS"
  [[ -f "$RESULTS/report.csv" ]] && cat "$RESULTS/report.csv"
  [[ "$keep" == 1 ]] && KEEP_STACK=1
  return "$rc"
}

main() {
  case "${1:-}" in
    -h|--help|help) usage; exit 0 ;;
    reset) [[ $# -eq 1 ]] || { usage >&2; exit 2; }; cmd_reset ;;
    rerun) shift; cmd_rerun "$@" ;;
    down) [[ $# -eq 1 ]] || { usage >&2; exit 2; }; cmd_down ;;
    --profile)
      [[ $# -ge 2 ]] || { usage >&2; exit 2; }
      local profile="$2" keep=0
      shift 2
      while (( $# )); do
        case "$1" in
          --keep) keep=1; shift ;;
          --image)
            [[ "$profile" == android-emu && "${2:-}" =~ ^(30|33|34)$ ]] || { usage >&2; exit 2; }
            E2E_ANDROID_IMAGE="$2"
            shift 2
            ;;
          *) usage >&2; exit 2 ;;
        esac
      done
      if ! [[ " $KNOWN_PROFILES " == *" $profile "* ]]; then
        printf 'unknown profile: %s\n\n' "$profile" >&2
        usage >&2
        exit 2
      fi
      if ! [[ " $SERVICES_YET " == *" $profile "* ]]; then
        printf 'profile %s is not available yet: no services are defined for it in this build of the harness\n' "$profile" >&2
        exit 3
      fi
      HARNESS_PROFILE="$profile"
      run_core "$keep"
      ;;
    *) usage >&2; exit 2 ;;
  esac
}

main "$@"
