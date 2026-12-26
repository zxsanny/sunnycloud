#!/usr/bin/env bash
# AZ-4448: deploys the MVP stack to rig (host `rig`) from a checkout on zxstation. No sudo anywhere; every ssh call is
# non-interactive (BatchMode, ConnectTimeout 10) and goes through the one function ssh_base. Runbook: _docs/04_deploy/rig_runbook.md.
#
# usage: rig-deploy.sh COMMAND [ARGS]
#   init [--oidc-id-file F] [--oidc-secret-file F] [--apple-key-file F]   once: folders, shared/.env from rig.env.example (only when missing),
#                                                    secret files (rig-secrets.sh runs on rig); F are local files, streamed
#                                                    file to file, never printed, removed from rig after use
#   replace-secrets [--oidc-secret-file F] [--apple-key-file F] [--apple-key-id ID]
#                                                    a new Google client secret and/or a new Apple key (with its Key ID)
#                                                    overwrite rig's copies (rig-secrets.sh --replace), then the api is
#                                                    recreated and probed; names only are printed (_docs/04_deploy/secrets.md)
#   preflight                                        ssh, docker, free space, env, secrets, edge port; nginx vhost is a warning
#   deploy [SHA]                                     SHA defaults to HEAD: upload the committed tree, build on rig (detached,
#                                                    watched every 30 s), up, wait healthy, probe on the loopback port
#   status                                           what runs, which release, disk, the two probes
#   rollback [SHA]                                   re-up an earlier release whose images are still on rig (default: previous-good)
#   logs [SERVICE] [LINES]                           compose logs of the release deployed last (default 100 lines)
# Environment: RIG_HOST (rig), RIG_ROOT (/azaion/sunnycloud), RIG_MEDIA (/azaion-media/sunnycloud), RIG_POLL_SECONDS (30),
#   RIG_STALL_TICKS (8: that many polls with no new build output = STALLED), RIG_HEALTH_TIMEOUT (900), RIG_MIN_FREE_GIB (40),
#   RIG_SSH (ssh; only the test of the watcher replaces it).
# Exit codes: 0 done, 1 a step failed, 2 usage, 3 build stalled, 4 build process gone, 5 rig unreachable.
# The build is long: the decoder image compiles libheif, libvips and ffmpeg (about 25 minutes the first time, then cached); the
# api and the worker compile Rust. It runs detached on rig (nohup setsid, log and exit-code files in $RIG_ROOT/logs), so a
# dropped ssh, this script or the laptop ending does not stop it; run `deploy` again with the same SHA to follow it, and when it
# has finished the images and the finished log are reused (nothing is built twice).
# shellcheck disable=SC2016 # the remote scripts are single-quoted on purpose: they expand on rig, not here
set -euo pipefail

RIG_HOST="${RIG_HOST:-rig}"
RIG_ROOT="${RIG_ROOT:-/azaion/sunnycloud}"
RIG_MEDIA="${RIG_MEDIA:-/azaion-media/sunnycloud}"
RIG_SSH="${RIG_SSH:-ssh}"
POLL="${RIG_POLL_SECONDS:-30}"
STALL_TICKS="${RIG_STALL_TICKS:-8}"
HEALTH_TIMEOUT="${RIG_HEALTH_TIMEOUT:-900}"
MIN_FREE_GIB="${RIG_MIN_FREE_GIB:-40}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

log() { printf '[rig-deploy] %s\n' "$*"; }
die() { printf '[rig-deploy] ERROR: %s\n' "$1" >&2; exit "${2:-1}"; }

# The one ssh call. SSH_LIMIT is the time limit of the call in seconds.
ssh_base() { timeout "${SSH_LIMIT:-120}" "$RIG_SSH" -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=4 "$RIG_HOST" "$@"; }

# Remote scripts are sent as base64 in the command line and run with `bash -c`, so stdin stays free (/dev/null, or a file
# streamed to the script) and no quoting of the login shell matters. Positional arguments reach the script as $1...
read -r -d '' PRELUDE <<'EOF' || true
set -euo pipefail
SHARED="$ROOT/shared"
LOGS="$ROOT/logs"
rcompose() { # rcompose SHA compose-args...: compose of that release, on the shared env file
  local sha="$1"; shift
  ( cd "$ROOT/releases/$sha" && set -a && . ./.rig-release && set +a && export RIG_TAG="${sha:0:12}" \
    && docker compose --env-file "$SHARED/.env" -f deploy/compose.yml -f deploy/rig/compose.rig.yml "$@" </dev/null )
}
env_value() { sed -n "s/^$1=//p" "$SHARED/.env" | tail -n 1; }
EOF

rrun_with() { # rrun_with <stdin file> <script> [args...]
  local input="$1" script="$2" b64 cmd="" arg
  shift 2
  b64="$(printf 'ROOT=%q\nMEDIA=%q\n%s\n%s\n' "$RIG_ROOT" "$RIG_MEDIA" "$PRELUDE" "$script" | base64 -w0)"
  for arg in "$@"; do cmd+=" $(printf '%q' "$arg")"; done
  ssh_base "bash -c \"\$(printf %s $b64 | base64 -d)\" rig-deploy$cmd" <"$input"
}
rrun() { rrun_with /dev/null "$@"; }

# ---- init -------------------------------------------------------------------------------------------------------------

cmd_init() {
  local id_file="" secret_file="" apple_key="" has_id=0 has_secret=0 has_apple=0
  while [[ $# -gt 0 ]]; do
    if [[ "$1" == --oidc-id-file && $# -ge 2 ]]; then id_file="$2"; shift 2
    elif [[ "$1" == --oidc-secret-file && $# -ge 2 ]]; then secret_file="$2"; shift 2
    elif [[ "$1" == --apple-key-file && $# -ge 2 ]]; then apple_key="$2"; shift 2
    else die "init: unknown argument $1" 2; fi
  done
  [[ -z "$id_file" || -s "$id_file" ]] || die "init: $id_file is missing or empty" 2
  [[ -z "$secret_file" || -s "$secret_file" ]] || die "init: $secret_file is missing or empty" 2
  [[ -z "$apple_key" || -s "$apple_key" ]] || die "init: $apple_key is missing or empty" 2
  log "init: folders on $RIG_HOST ($RIG_ROOT, $RIG_MEDIA)"
  rrun 'mkdir -p "$ROOT/releases" "$ROOT/shared/secrets" "$ROOT/scratch" "$ROOT/logs" "$MEDIA/blobs" "$MEDIA/db"; chmod 700 "$SHARED/secrets"'
  rrun_with "$REPO_ROOT/deploy/rig/rig.env.example" '
    if [ -e "$SHARED/.env" ]; then echo "kept    shared/.env"; exit 0; fi
    umask 077; cat > "$SHARED/.env.tmp"; mv "$SHARED/.env.tmp" "$SHARED/.env"; echo "created shared/.env (edit it on rig if a value differs)"'
  if [[ -n "$id_file" ]]; then
    has_id=1; rrun_with "$id_file" 'umask 077; mkdir -p "$SHARED/incoming"; cat > "$SHARED/incoming/oidc_client_id"'
  fi
  if [[ -n "$secret_file" ]]; then
    has_secret=1; rrun_with "$secret_file" 'umask 077; mkdir -p "$SHARED/incoming"; cat > "$SHARED/incoming/oidc_client_secret"'
  fi
  if [[ -n "$apple_key" ]]; then
    has_apple=1; rrun_with "$apple_key" 'umask 077; mkdir -p "$SHARED/incoming"; cat > "$SHARED/incoming/apple_p8"'
  fi
  rrun_with "$REPO_ROOT/deploy/rig/rig-secrets.sh" '
    args=()
    if [ "$1" = 1 ]; then args+=(--oidc-id-file "$SHARED/incoming/oidc_client_id"); fi
    if [ "$2" = 1 ]; then args+=(--oidc-secret-file "$SHARED/incoming/oidc_client_secret"); fi
    if [ "$3" = 1 ]; then args+=(--apple-key-file "$SHARED/incoming/apple_p8"); fi
    rc=0
    RIG_SHARED_DIR="$SHARED" bash -s -- "${args[@]}" || rc=$?
    rm -f "$SHARED/incoming/oidc_client_id" "$SHARED/incoming/oidc_client_secret" "$SHARED/incoming/apple_p8"
    exit "$rc"' "$has_id" "$has_secret" "$has_apple"
  log "init done: next is preflight"
}

# ---- replace-secrets --------------------------------------------------------------------------------------------------
# A step failed: the uploaded values must not stay on rig beside the ones in use.
drop_incoming() {
  rrun 'rm -f "$SHARED/incoming/oidc_client_secret" "$SHARED/incoming/apple_p8"' \
    || die "replace-secrets failed and rig does not answer: run it again, or delete $RIG_ROOT/shared/incoming/ on rig (it may hold a new value)"
  die "replace-secrets failed: the uploaded files are removed from rig and the api was not recreated; run it again"
}

# The api is the only service that mounts the client secret and the Apple key (deploy/compose.yml). A secret file is a bind
# mount of the file as it was when the container started, so the api is recreated, not restarted.
cmd_replace_secrets() {
  local secret_file="" apple_key="" apple_key_id="" has_secret=0 has_apple=0 cur
  while [[ $# -gt 0 ]]; do
    if [[ "$1" == --oidc-secret-file && $# -ge 2 ]]; then secret_file="$2"; shift 2
    elif [[ "$1" == --apple-key-file && $# -ge 2 ]]; then apple_key="$2"; shift 2
    elif [[ "$1" == --apple-key-id && $# -ge 2 ]]; then apple_key_id="$2"; shift 2
    else die "replace-secrets: unknown argument $1" 2; fi
  done
  [[ -n "$secret_file$apple_key" ]] || die "replace-secrets: give --oidc-secret-file and/or --apple-key-file" 2
  [[ -z "$apple_key" || -n "$apple_key_id" ]] || die "replace-secrets: a new Apple key has a new Key ID: give --apple-key-id" 2
  [[ -z "$secret_file" || -s "$secret_file" ]] || die "replace-secrets: $secret_file is missing or empty" 2
  [[ -z "$apple_key" || -s "$apple_key" ]] || die "replace-secrets: $apple_key is missing or empty" 2
  cur="$(rrun 'cat "$SHARED/current"')" || die "replace-secrets: no release is deployed on rig (shared/current)"
  if [[ -n "$secret_file" ]]; then
    has_secret=1; rrun_with "$secret_file" 'umask 077; mkdir -p "$SHARED/incoming"; cat > "$SHARED/incoming/oidc_client_secret"' || drop_incoming
  fi
  if [[ -n "$apple_key" ]]; then
    has_apple=1; rrun_with "$apple_key" 'umask 077; mkdir -p "$SHARED/incoming"; cat > "$SHARED/incoming/apple_p8"' || drop_incoming
  fi
  rrun_with "$REPO_ROOT/deploy/rig/rig-secrets.sh" '
    args=(--replace)
    if [ "$1" = 1 ]; then args+=(--oidc-secret-file "$SHARED/incoming/oidc_client_secret"); fi
    if [ "$2" = 1 ]; then args+=(--apple-key-file "$SHARED/incoming/apple_p8"); fi
    if [ -n "$3" ]; then args+=(--apple-key-id "$3"); fi
    rc=0
    RIG_SHARED_DIR="$SHARED" bash -s -- "${args[@]}" || rc=$?
    rm -f "$SHARED/incoming/oidc_client_secret" "$SHARED/incoming/apple_p8"
    exit "$rc"' "$has_secret" "$has_apple" "$apple_key_id" || drop_incoming
  log "recreating the api of ${cur:0:12} so it reads the new files"
  SSH_LIMIT=300 rrun 'rcompose "$1" up -d --no-build --no-deps --force-recreate api' "$cur" || die "the api did not start again: read 'rig-deploy.sh logs api'"
  wait_healthy "$cur" || die "the stack is not healthy after the api was recreated"
  probe || die "the loopback probe failed"
  log "replace-secrets done: check sign-in, then disable the old secret or revoke the old key at the provider"
}

# ---- preflight --------------------------------------------------------------------------------------------------------

cmd_preflight() {
  local names=()
  while IFS= read -r name; do names+=("$name"); done < <(bash "$REPO_ROOT/deploy/rig/rig-secrets.sh" --list)
  log "preflight on $RIG_HOST"
  rrun '
    fails=0
    ok() { echo "PASS $*"; }
    warn() { echo "WARN $*"; }
    bad() { echo "FAIL $*"; fails=$((fails + 1)); }
    min_gib="$1"; shift
    ok "ssh reaches $(hostname)"
    if ver="$(docker info --format "{{.ServerVersion}}" </dev/null)"; then ok "docker $ver"; else bad "docker does not answer"; fi
    cv="$(docker compose version --short </dev/null)" || cv=0
    if [ "$(printf "%s\n2.24.0\n" "${cv#v}" | sort -V | head -n 1)" = 2.24.0 ]; then ok "compose $cv (needs 2.24 or newer)"; else bad "compose $cv is older than 2.24"; fi
    for d in "$ROOT" "$MEDIA"; do if [ -d "$d" ] && [ -w "$d" ]; then ok "$d is writable"; else bad "$d is missing or not writable (rig-deploy.sh init)"; fi; done
    droot="$(docker info --format "{{.DockerRootDir}}" </dev/null)" || droot=""
    for d in "$ROOT" "$MEDIA" "$droot"; do
      if [ -z "$d" ] || [ ! -e "$d" ]; then warn "free space of \"$d\" cannot be read here (docker root: the folders above are on the same disk)"; continue; fi
      free="$(df -Pk "$d" | awk "NR==2 {printf \"%d\", \$4 / 1048576}")"
      if [ "$free" -ge "$min_gib" ]; then ok "$d: $free GiB free"; else bad "$d: $free GiB free, need $min_gib"; fi
    done
    if [ -s "$SHARED/.env" ]; then ok "shared/.env present"; else bad "shared/.env is missing (rig-deploy.sh init)"; fi
    port=""
    if [ -s "$SHARED/.env" ]; then
      port="$(env_value RIG_EDGE_PORT)"
      if grep -Eq "^SUNNYCLOUD_OIDC_CLIENT_ID=.+" "$SHARED/.env"; then ok "SUNNYCLOUD_OIDC_CLIENT_ID is set"; else bad "SUNNYCLOUD_OIDC_CLIENT_ID is empty in shared/.env (init --oidc-id-file)"; fi
    fi
    for name in "$@"; do
      if [ ! -e "$SHARED/secrets/$name" ]; then bad "secret $name is missing (rig-deploy.sh init)"; continue; fi
      if [ "$name" = provider_oidc_client_secret ] && [ ! -s "$SHARED/secrets/$name" ]; then bad "secret $name is empty (init --oidc-secret-file)"; else ok "secret $name present"; fi
    done
    if [ -z "$port" ]; then bad "RIG_EDGE_PORT is not set in shared/.env"
    elif [ -n "$(ss -ltnH "sport = :$port")" ]; then
      own="$(docker ps --filter label=com.docker.compose.project=sunnycloud --filter "publish=$port" --format "{{.Names}}" </dev/null)"
      if [ -n "$own" ]; then ok "edge port $port is held by our own $own"; else bad "edge port $port is in use by another process"; fi
    else ok "edge port $port is free"; fi
    # networks that hold or lie in 172.29.0.0/24 or 172.29.1.0/24; another part of 172.29.x.x is no conflict
    ours="(^| )(172\.29\.[01]\.[0-9./]+|172\.28\.0\.0/1[45]|172\.24\.0\.0/13|172\.16\.0\.0/12|172\.0\.0\.0/8|0\.0\.0\.0/0)( |$)"
    taken="$(docker network ls -q </dev/null | xargs -r docker network inspect --format "{{.Name}} {{range .IPAM.Config}}{{.Subnet}} {{end}}" | grep -v "^sunnycloud_" | grep -E "$ours" || true)"
    routes="$(ip -4 route | grep -E "$ours" || true)"
    # the bridges of our own running networks (br-<network id>) are not a conflict
    for id in $(docker network ls -q --filter "name=^sunnycloud_" </dev/null); do routes="$(printf "%s\n" "$routes" | grep -v "dev br-$id " || true)"; done
    if [ -z "$taken$routes" ]; then ok "172.29.0.0/24 and 172.29.1.0/24 (the fixed sunnycloud networks) overlap no docker network or route"
    else bad "172.29.0.x or 172.29.1.x is already used: $taken $routes (the fixed subnets of deploy/compose.yml, Caddyfile.rig and the trusted proxies must change together)"; fi
    shopt -s nullglob
    if grep -lE "server_name[[:space:]].*drive\.zxsanny\.com" /etc/nginx/sites-enabled/* /etc/nginx/conf.d/*; then ok "nginx vhost for drive.zxsanny.com is enabled"
    else warn "no enabled nginx vhost for drive.zxsanny.com yet (the owner installs deploy/rig/nginx-drive.zxsanny.com.conf)"; fi
    [ "$fails" -eq 0 ]' "$MIN_FREE_GIB" "${names[@]}"
}

# ---- deploy -----------------------------------------------------------------------------------------------------------

resolve_sha() { # resolve_sha <rev>: the full commit id
  local sha
  sha="$(git -C "$REPO_ROOT" rev-parse --verify "$1^{commit}")" || die "$1 is not a commit of this checkout" 2
  [[ "$sha" =~ ^[0-9a-f]{40}$ ]] || die "unexpected commit id $sha" 2
  printf '%s' "$sha"
}

upload() { # upload <sha>
  local sha="$1" ts date
  if rrun '[ -f "$ROOT/releases/$1/.rig-release" ]' "$sha"; then log "release ${sha:0:12} is already on rig"; return 0; fi
  ts="$(git -C "$REPO_ROOT" show -s --format=%ct "$sha")"
  date="$(date -u -d "@$ts" +%Y%m%d)"
  log "uploading the committed tree of ${sha:0:12} (git archive over ssh)"
  git -C "$REPO_ROOT" archive --format=tar "$sha" | SSH_LIMIT=1800 rrun_with /dev/stdin '
    part="$ROOT/releases/$1.partial"
    rm -rf "$part"; mkdir -p "$part"; tar -x -C "$part"
    printf "RIG_REVISION=%s\nRIG_BUILD_TIMESTAMP=%s\nRIG_BUILD_DATE=%s\n" "$1" "$2" "$3" > "$part/.rig-release"
    mv "$part" "$ROOT/releases/$1"' "$sha" "$ts" "$date"
}

# Starts the detached build of the three images, attaches to one that runs, or reports that the images exist.
START_BUILD='
  sha="$1"; short="${1:0:12}"
  log="$LOGS/build-$short.log"; exitf="$LOGS/build-$short.exit"; pidf="$LOGS/build-$short.pid"
  have=1
  for img in sunnycloud-api sunnycloud-worker sunnycloud-decoder; do
    if [ -z "$(docker images -q "$img:$short" </dev/null)" ]; then have=0; fi
  done
  if [ "$have" = 1 ]; then echo IMAGES_PRESENT; exit 0; fi
  if [ -s "$pidf" ] && [ -d "/proc/$(cat "$pidf")" ] && [ ! -f "$exitf" ]; then echo ATTACHED; exit 0; fi
  rm -f "$exitf" "$pidf"
  nohup setsid bash -c "echo \$\$ > \"\$1\"; cd \"\$2\"; set -a; . ./.rig-release; set +a; export RIG_TAG=\"\$3\"; rc=0
    for s in decoder-general api worker; do
      echo \"=== build \$s \$(date -u +%FT%TZ)\"
      docker compose --progress plain --env-file \"\$4\" -f deploy/compose.yml -f deploy/rig/compose.rig.yml build \"\$s\" </dev/null || { rc=\$?; break; }
    done
    echo \"=== exit \$rc \$(date -u +%FT%TZ)\"
    echo \"\$rc\" > \"\$5.tmp\"; mv \"\$5.tmp\" \"\$5\"" _ "$pidf" "$ROOT/releases/$sha" "$short" "$SHARED/.env" "$exitf" >> "$log" 2>&1 </dev/null &
  for _ in $(seq 1 50); do if [ -s "$pidf" ]; then break; fi; sleep 0.2; done
  echo STARTED'

# One line per poll: STATE running|exited|dead EXIT <code>|- SIZE <bytes of log> AGE <seconds since the last write> LAST <last line>
TICK='
  short="${1:0:12}"
  log="$LOGS/build-$short.log"; exitf="$LOGS/build-$short.exit"; pidf="$LOGS/build-$short.pid"
  size=0; age=0; last=""
  if [ -f "$log" ]; then
    size="$(stat -c %s "$log")"; age=$(( $(date +%s) - $(stat -c %Y "$log") )); last="$(tail -n 1 "$log" | tr -d "\r" | cut -c1-110)"
  fi
  state=dead; rc=-
  if [ -f "$exitf" ]; then state=exited; rc="$(cat "$exitf")"
  elif [ -s "$pidf" ] && [ -d "/proc/$(cat "$pidf")" ]; then state=running; fi
  echo "STATE $state EXIT $rc SIZE $size AGE $age LAST $last"'

watch_build() { # watch_build <sha>: polls every $POLL s; returns 0 DONE, 1 FAILED, 3 STALLED, 4 DEAD, 5 rig unreachable
  local sha="$1" out state rc size age last prev=-1 quiet=0 unreachable=0 started now
  started="$(date +%s)"
  while true; do
    if ! out="$(rrun "$TICK" "$sha")"; then
      unreachable=$((unreachable + 1))
      log "build ${sha:0:12}: poll failed ($unreachable), retrying; the build keeps running on rig"
      if [[ "$unreachable" -ge 10 ]]; then log "rig unreachable for 10 polls: run deploy again later to follow the build"; return 5; fi
      sleep "$POLL"; continue
    fi
    unreachable=0
    read -r _ state _ rc _ size _ age _ last <<<"$out"
    now="$(date +%s)"
    if [[ "$state" == exited ]]; then
      if [[ "$rc" == 0 ]]; then log "build ${sha:0:12}: DONE after $((now - started))s"; return 0; fi
      log "build ${sha:0:12}: FAILED (exit $rc); last lines of $RIG_ROOT/logs/build-${sha:0:12}.log:"
      rrun 'tail -n 30 "$LOGS/build-${1:0:12}.log"' "$sha" || true
      return 1
    fi
    if [[ "$state" != running ]]; then
      log "build ${sha:0:12}: DEAD (no process, no exit file); last: $last"
      return 4
    fi
    if [[ "$size" != "$prev" ]]; then quiet=0; state=PROGRESSING; else quiet=$((quiet + 1)); state=QUIET; fi
    prev="$size"
    log "build ${sha:0:12}: $state elapsed=$((now - started))s log=${size}B last-write=${age}s ago | $last"
    if [[ "$quiet" -ge "$STALL_TICKS" ]]; then
      log "build ${sha:0:12}: STALLED ($quiet polls without output; last: $last). The process is still alive on rig; look at it before waiting more."
      return 3
    fi
    sleep "$POLL"
  done
}

build() { # build <sha>
  local sha="$1" what
  what="$(rrun "$START_BUILD" "$sha")" || die "the build could not be started on rig (ssh or docker failed): nothing was changed"
  if [[ "$what" == IMAGES_PRESENT ]]; then log "images sunnycloud-{api,worker,decoder}:${sha:0:12} are on rig: build skipped"; return 0; fi
  log "build $what: three images (decoder first). The decoder compiles libheif, libvips and ffmpeg: about 25 minutes the first time."
  watch_build "$sha" || return $?
  local missing
  missing="$(rrun 'for img in sunnycloud-api sunnycloud-worker sunnycloud-decoder; do if [ -z "$(docker images -q "$img:${1:0:12}" </dev/null)" ]; then echo "$img"; fi; done' "$sha")"
  [[ -z "$missing" ]] || die "build finished but images are missing: $missing"
}

# What https://<site>/lend/ hands to a computer that lends a disk, packed from the release that is about to run. Readable for
# Caddy, which has no right to read past the modes; each file is replaced whole.
publish_lend() { # publish_lend <sha>
  log "packing the setup file for lending computers from ${1:0:12}"
  rrun 'src="$ROOT/releases/$1/deploy/storage-machine"; [ -f "$src/lend.sh" ] || { echo "this release has no lend.sh: the file is left as it is"; mkdir -p "$SHARED/lend"; exit 0; }
    new="$SHARED/lend.new"; rm -rf "$new"; mkdir -p "$new" "$SHARED/lend"
    bash "$src/storage-machine.sh" pack "sunnycloud-api:${1:0:12}" "$new/sunnycloud-storage-machine.tar.gz"
    cp "$src/lend.sh" "$new/lend.sh"
    chmod 755 "$SHARED/lend"; chmod 644 "$new"/*
    mv -f "$new"/* "$SHARED/lend/"; rmdir "$new"' "$1" || die "the setup file for lending computers could not be packed: nothing was changed on the running stack"
}

up() { # up <sha>
  # An older release would start on the database left behind in the volume sunnycloud_pgdata.
  rrun 'grep -q "DB_PATH" "$ROOT/releases/$1/deploy/rig/compose.rig.yml"' "$1" \
    || die "release ${1:0:12} is from before the database moved to DB_PATH and would start on the old copy: nothing was changed (rig_runbook.md, \"Database folder\")"
  log "compose up -d (no build) for ${1:0:12}"
  SSH_LIMIT=900 rrun 'echo "$1" > "$SHARED/current"; rcompose "$1" up -d --no-build' "$1" \
    || die "compose up failed for ${1:0:12}: the stack may be half started; read 'rig-deploy.sh status' and 'logs', then 'rig-deploy.sh rollback' to the last good release"
}

wait_healthy() { # wait_healthy <sha>: every service up and healthy, the one-shots (migrate, volumes-init, db-roles, db-tls) finished with 0
  local sha="$1" deadline out svc state health code ok bad count
  deadline=$(($(date +%s) + HEALTH_TIMEOUT))
  while true; do
    if out="$(rrun 'rcompose "$1" ps -a --format "{{.Service}}|{{.State}}|{{.Health}}|{{.ExitCode}}"' "$sha")"; then
      ok=1; bad=""; count=0
      while IFS='|' read -r svc state health code; do
        [[ -n "$svc" ]] || continue
        count=$((count + 1))
        if [[ "$svc" == migrate || "$svc" == volumes-init || "$svc" == db-roles || "$svc" == db-tls ]]; then
          if [[ "$state" != exited ]]; then ok=0; elif [[ "$code" != 0 ]]; then bad+=" $svc(exit $code)"; fi
        else
          if [[ "$state" == exited || "$state" == dead ]]; then bad+=" $svc($state)"; fi
          if [[ "$state" != running || "$health" != healthy ]]; then ok=0; fi
        fi
      done <<<"$out"
      [[ "$count" -ge 8 ]] || ok=0
      if [[ -n "$bad" ]]; then log "FAILED:$bad"; printf '%s\n' "$out"; return 1; fi
      if [[ "$ok" == 1 ]]; then log "all $count services are up and healthy"; return 0; fi
      log "waiting for health: $(printf '%s' "$out" | tr '\n' ' ')"
    else
      log "poll failed, retrying"
    fi
    if [[ "$(date +%s)" -ge "$deadline" ]]; then
      log "FAILED: not healthy after ${HEALTH_TIMEOUT}s"; printf '%s\n' "${out:-}"
      rrun 'rcompose "$1" logs --no-color --tail 20' "$sha" || true
      return 1
    fi
    sleep 10
  done
}

probe() { # probe: the loopback port of the edge, as nginx reaches it
  rrun '
    port="$(env_value RIG_EDGE_PORT)"; fails=0
    for path in / /api/v1/server-info; do
      out="$(curl -sS -o /dev/null --max-time 15 -w "%{http_code} %{content_type}" "http://127.0.0.1:$port$path")" || out="curl failed"
      echo "probe 127.0.0.1:$port$path -> $out"
      if [ "${out%% *}" != 200 ]; then fails=1; fi
    done
    if curl -sS -D - -o /dev/null --max-time 15 "http://127.0.0.1:$port/" | grep -i "^content-security-policy:" | cut -c1-60; then echo "probe: web app answers carry a Content-Security-Policy"
    else echo "probe: NO Content-Security-Policy on /"; fails=1; fi
    [ "$fails" -eq 0 ]'
}

record_good() { # record_good <sha>: last-good is the release that passed; previous-good is the one it replaced
  rrun 'prev=""; if [ -f "$SHARED/last-good" ]; then prev="$(cat "$SHARED/last-good")"; fi
    if [ -n "$prev" ] && [ "$prev" != "$1" ]; then echo "$prev" > "$SHARED/previous-good"; fi
    echo "$1" > "$SHARED/last-good"' "$1"
}

cmd_deploy() {
  local sha rc=0
  sha="$(resolve_sha "${1:-HEAD}")"
  if [[ -n "$(git -C "$REPO_ROOT" status --porcelain)" ]]; then log "note: uncommitted changes are not deployed; only the committed tree of ${sha:0:12} is"; fi
  cmd_preflight || die "preflight failed: fix the FAIL lines above"
  upload "$sha"
  build "$sha" || { rc=$?; log "build did not finish (exit $rc); nothing was changed on the running stack"; exit "$rc"; }
  publish_lend "$sha"
  up "$sha"
  wait_healthy "$sha" || die "the stack is not healthy; rollback with: rig-deploy.sh rollback (previous-good), logs with: rig-deploy.sh logs"
  probe || die "the loopback probe failed"
  record_good "$sha"
  log "deployed ${sha:0:12}; last-good recorded. Public check after the owner's nginx step: https://drive.zxsanny.com/"
}

cmd_rollback() {
  local sha="${1:-}" short
  if [[ -z "$sha" ]]; then sha="$(rrun 'cat "$SHARED/previous-good"')" || die "no previous-good recorded: name a release"; fi
  [[ "$sha" =~ ^[0-9a-f]{40}$ ]] || die "rollback: $sha is not a full commit id" 2
  short="${sha:0:12}"
  rrun '[ -f "$ROOT/releases/$1/.rig-release" ]' "$sha" || die "release $short is not on rig"
  [[ "$(rrun 'for img in sunnycloud-api sunnycloud-worker sunnycloud-decoder; do docker images -q "$img:${1:0:12}" </dev/null; done | wc -l' "$sha")" -ge 3 ]] \
    || die "images of $short are gone from rig: deploy it again"
  log "rollback to $short (a release that applied a database migration cannot be rolled back this way: the api refuses an older schema)"
  publish_lend "$sha"
  up "$sha"
  wait_healthy "$sha" || die "rolled-back stack is not healthy"
  probe || die "the loopback probe failed"
  record_good "$sha"
  log "rolled back to $short"
}

cmd_status() {
  rrun '
    for f in current last-good previous-good; do
      if [ -f "$SHARED/$f" ]; then echo "$f: $(cat "$SHARED/$f")"; else echo "$f: none"; fi
    done
    cur="$(cat "$SHARED/current")"
    rcompose "$cur" ps -a
    df -Pk "$ROOT" "$MEDIA" | awk "NR>1 {printf \"%s: %d GiB free\n\", \$6, \$4 / 1048576}"'
  probe || true
}

cmd_logs() { rrun 'rcompose "$(cat "$SHARED/current")" logs --no-color --tail "$2" ${1:+"$1"}' "${1:-}" "${2:-100}"; }

main() {
  local cmd="${1:-}"
  [[ $# -eq 0 ]] || shift
  if [[ "$cmd" == init ]]; then cmd_init "$@"
  elif [[ "$cmd" == replace-secrets ]]; then cmd_replace_secrets "$@"
  elif [[ "$cmd" == preflight ]]; then cmd_preflight
  elif [[ "$cmd" == deploy ]]; then cmd_deploy "$@"
  elif [[ "$cmd" == status ]]; then cmd_status
  elif [[ "$cmd" == rollback ]]; then cmd_rollback "$@"
  elif [[ "$cmd" == logs ]]; then cmd_logs "$@"
  else sed -n '2,/^set -euo/p' "${BASH_SOURCE[0]}" | sed '$d' >&2; exit 2; fi
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then main "$@"; fi
