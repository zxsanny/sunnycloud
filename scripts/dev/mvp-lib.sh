#!/usr/bin/env bash
# Shared settings and helpers of the mvp-*.sh scripts. Source it; do not run it.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MVP_SECRETS="${MVP_SECRETS:-$REPO_ROOT/secrets-dev}"
MVP_DATA="${MVP_DATA:-/develop/zxsanny/sunnycloud-data}"
MVP_RUN="$MVP_DATA/run"
# The web folder Caddy mounts: releases/<utc stamp>/ are copied builds, current is a symlink to the live one.
MVP_WEB="${MVP_WEB:-$MVP_DATA/web}"
WEB_RELEASES_KEPT=3
MVP_COMPOSE="$REPO_ROOT/deploy/compose/compose.mvp.yml"
MVP_ENV_FILE="$MVP_SECRETS/mvp.env"
MVP_TARGET="${CARGO_TARGET_DIR:-/develop/zxsanny/targets/stack}"
BIN_DIR="$MVP_TARGET/release"
BUN="${BUN:-$(command -v bun || printf '%s/.bun/bin/bun' "$HOME")}"
# Used by mvp-up, -down and -status.
# Process name -> binary. The two decoders are two instances of decoder-runner (09: one per lane).
# shellcheck disable=SC2034 # used by the scripts that source this file
PROCESSES=(office api worker decoder-interactive decoder-general)
PLACEHOLDER_PREFIX="PLACEHOLDER"

log() { printf '[mvp] %s\n' "$*"; }
die() { printf '[mvp] ERROR: %s\n' "$*" >&2; exit 1; }

compose() { WEB_ROOT="$MVP_WEB" docker compose -f "$MVP_COMPOSE" "$@"; }

# Exports the host-process configuration: mvp.env plus the OIDC client id and the ACME email from their files.
load_env() {
  [ -f "$MVP_ENV_FILE" ] || die "$MVP_ENV_FILE is missing: run scripts/dev/mvp-secrets.sh"
  export MVP_SECRETS MVP_DATA MVP_RUN
  set -a
  # shellcheck disable=SC1090
  . "$MVP_ENV_FILE"
  export SUNNYCLOUD_OIDC_CLIENT_ID
  SUNNYCLOUD_OIDC_CLIENT_ID="$(tr -d '\r\n' < "$MVP_SECRETS/oidc_client_id")"
  # The worker hands the scratch folders to this group (decoder_gid); the decoders run as the same user.
  export SUNNYCLOUD_DECODER_GID
  SUNNYCLOUD_DECODER_GID="$(id -g)"
  # A folder of its own: the api sees the folder, so a socket made anew after a restart reaches it.
  export SUNNYCLOUD_OFFICE_SOCKET="$MVP_RUN/office/office.sock"
  mkdir -p "$MVP_RUN/office"
  set +a
  export PUBLIC_HOST="${PUBLIC_HOST:-drive.zxsanny.com}"
}

is_placeholder() { [[ "$(tr -d '\r\n' < "$1")" == "$PLACEHOLDER_PREFIX"* ]]; }

log_file() { printf '%s/%s.log' "$MVP_RUN" "$1"; }
unit_of() { printf 'sunnycloud-mvp-%s.service' "$1"; }

# `systemctl --user` is the supervisor: Restart=always keeps each process alive (user lingering keeps the
# user manager across logouts and reboots; units are transient, so mvp-up.sh recreates them).
userctl() { systemctl --user "$@"; }

require_systemd_user() {
  userctl show --property=Version > /dev/null || die "systemctl --user does not work on this host"
}

# A property of a unit, for example ActiveState, MainPID or NRestarts.
unit_property() { userctl show --property="$2" --value "$(unit_of "$1")"; }

unit_active() { [ "$(unit_property "$1" ActiveState)" = active ]; }

binary_of() {
  case "$1" in
    api) printf '%s/sunnycloud' "$BIN_DIR" ;;
    worker) printf '%s/sunnycloud-worker' "$BIN_DIR" ;;
    decoder-*) printf '%s/decoder-runner' "$BIN_DIR" ;;
    office) printf '%s/office-runner' "$BIN_DIR" ;;
    *) die "unknown process $1" ;;
  esac
}

# Environment that differs per process.
process_env() {
  case "$1" in
    decoder-interactive)
      printf '%s\n' "SUNNYCLOUD_DECODER_SOCKET_PATH=$SUNNYCLOUD_WORKER_SOCK_INTERACTIVE" \
        "SUNNYCLOUD_DECODER_SCRATCH_ROOT=$SUNNYCLOUD_WORKER_SCRATCH_INTERACTIVE" ;;
    decoder-general)
      printf '%s\n' "SUNNYCLOUD_DECODER_SOCKET_PATH=$SUNNYCLOUD_WORKER_SOCK_GENERAL" \
        "SUNNYCLOUD_DECODER_SCRATCH_ROOT=$SUNNYCLOUD_WORKER_SCRATCH_GENERAL" ;;
  esac
}

# Directories the decoder finds its tools in: it refuses to start without vipsthumbnail, vipsheader, ffmpeg and
# ffprobe on PATH, and a transient unit starts with a minimal environment.
SUPERVISED_PATH="/usr/local/bin:/usr/bin:/bin"
# shellcheck disable=SC2034 # used by mvp-up.sh and mvp-status.sh
MEDIA_TOOLS=(vipsthumbnail vipsheader ffmpeg ffprobe)
DECODER_INIT="${DECODER_INIT:-/usr/bin/docker-init}"

# Every process runs as the login user, who holds ~/.ssh, the age key, other projects under /develop and the
# `docker` group (that is root on this host). So every unit gets this base (security audit 2026-11-30, I1 and I3):
# no privileges or capabilities, a read-only root, /develop and /run replaced by empty read-only folders (each
# process binds back only what it needs), home, /run/user and /tmp hidden, its own PID namespace (no other process
# and no /proc/<pid>/environ), no new namespaces, kernel settings read-only and system calls limited to
# @system-service. Prints one --property argument per line.
hardening_base() {
  printf -- '--property=%s\n' NoNewPrivileges=yes CapabilityBoundingSet= ReadOnlyPaths=/ \
    PrivateUsers=yes PrivatePIDs=yes ProtectProc=invisible ProcSubset=pid ProtectHome=yes PrivateTmp=yes \
    TemporaryFileSystem=/develop:ro TemporaryFileSystem=/run:ro \
    RestrictNamespaces=yes LockPersonality=yes RestrictRealtime=yes RestrictSUIDSGID=yes \
    ProtectKernelTunables=yes ProtectKernelModules=yes ProtectKernelLogs=yes ProtectControlGroups=yes \
    ProtectClock=yes ProtectHostname=yes SystemCallArchitectures=native \
    SystemCallFilter=@system-service SystemCallFilter=~@debug SystemCallErrorNumber=EPERM
}

# The api and the worker: the base plus TCP (the api talks to Postgres and the identity providers, the worker to
# the api's internal listener) and the resolver folder for DNS. The api binds back the secrets folder read-only
# without the files it never reads (the Postgres superuser password, the migrator URL, mvp.env) and the blob
# store; the worker binds back only its token, the scratch folders and the decoder sockets' folder.
# Sets `isolation` of start_process.
service_isolation() {
  local name="$1" line
  isolation=()
  while IFS= read -r line; do isolation+=("$line"); done < <(hardening_base)
  isolation+=("--property=RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK"
    --property=MemoryDenyWriteExecute=yes --property=BindReadOnlyPaths=/run/systemd/resolve
    "--property=BindReadOnlyPaths=$(binary_of "$name")")
  case "$name" in
    api)
      isolation+=("--property=BindReadOnlyPaths=$MVP_SECRETS $MVP_RUN/office" "--property=BindPaths=$SUNNYCLOUD_BLOB_ROOT"
        # Where a data server or a lent computer sends a repair; unset in an mvp.env older than 2026-12-22.
        ${SUNNYCLOUD_DATA_SERVER_REPAIR_ROOT:+"--property=BindPaths=-$SUNNYCLOUD_DATA_SERVER_REPAIR_ROOT"}
        "--property=InaccessiblePaths=-$MVP_SECRETS/postgres_password -$MVP_SECRETS/mvp.env") ;;
    worker)
      isolation+=("--property=BindReadOnlyPaths=$MVP_SECRETS/worker_api_token"
        "--property=BindPaths=$SUNNYCLOUD_WORKER_SCRATCH_GENERAL $SUNNYCLOUD_WORKER_SCRATCH_INTERACTIVE $(dirname "$SUNNYCLOUD_WORKER_SOCK_GENERAL")"
        "--property=InaccessiblePaths=-$MVP_RUN/api.log -$MVP_RUN/build.log") ;;
    *) die "service_isolation: unknown process $name" ;;
  esac
}

# The decoder's self-check (10 section 4) refuses a runner that is not isolated, and a bare user unit has the whole
# user's rights. These properties give the unit the properties the check reads, the way the container does: no new
# privileges, an empty capability set, a read-only root with only its socket and scratch folders writable, no network
# (the socket is a file path, so the worker still reaches it) and an environment of the decoder's own keys only.
# On top of the base, a decoder has no network at all (unix sockets only) and binds back only its binary, its
# socket folder (with the api and worker logs hidden) and its scratch folder. No MemoryDenyWriteExecute: libvips
# generates code at run time (orc).
# Sets `isolation`, `setenv` and `command` of start_process.
decoder_isolation() {
  local name="$1" entry var line socket_dir="" scratch=""
  while IFS= read -r entry; do
    case "$entry" in
      SUNNYCLOUD_DECODER_SOCKET_PATH=*) socket_dir="$(dirname "${entry#*=}")" ;;
      SUNNYCLOUD_DECODER_SCRATCH_ROOT=*) scratch="${entry#*=}" ;;
    esac
  done < <(process_env "$name")
  [ -n "$socket_dir" ] && [ -n "$scratch" ] || die "$name: socket path or scratch root is not set"
  isolation=()
  while IFS= read -r line; do isolation+=("$line"); done < <(hardening_base)
  isolation+=(--property=PrivateNetwork=yes --property=RestrictAddressFamilies=AF_UNIX
    "--property=BindReadOnlyPaths=$(binary_of "$name")" "--property=BindPaths=$socket_dir $scratch"
    "--property=InaccessiblePaths=-$socket_dir/api.log -$socket_dir/worker.log -$socket_dir/build.log")
  # systemd hands a user unit the manager's whole environment; `env -i` leaves the unit's own keys and nothing else.
  local -a keys=()
  while IFS= read -r var; do
    keys+=("$var=${!var}")
  done < <(compgen -e | grep -E '^SUNNYCLOUD_(ENVIRONMENT|DECODER_|PHOTO_|VIDEO_)')
  while IFS= read -r entry; do
    [ -n "$entry" ] && keys+=("$entry")
  done < <(process_env "$name")
  setenv=()
  # PrivatePIDs makes the first process PID 1, and the kernel drops SIGTERM for a PID 1 without a handler, so a stop
  # would wait out TimeoutStopSec. tini (Docker's docker-init) is PID 1 instead, as `init: true` does for the
  # decoder container. The api and the worker handle SIGTERM themselves.
  [ -x "$DECODER_INIT" ] || die "$DECODER_INIT is missing: the decoders need it as PID 1 (Docker's tini)"
  command=("$DECODER_INIT" -- env -i "PATH=$SUPERVISED_PATH" "${keys[@]}" "${command[@]}")
}

# The Word engine of the Office process, from a copy: src/word is never written to.
build_word() {
  [ -x "$BUN" ] || die "bun not found (set BUN=/path/to/bun)"
  mkdir -p "$MVP_TARGET/word"
  rsync -a --delete --exclude node_modules --exclude dist "$REPO_ROOT/src/word/" "$MVP_TARGET/word/"
  (cd "$MVP_TARGET/word" && PATH="$(dirname "$BUN"):$PATH" && bun install --frozen-lockfile --production && bun run build)
}

# The Office process reads files that people upload (ADR-009): no network, its socket folder and nothing else, and an
# environment of that one setting. It puts each of its engines behind Landlock itself, hence the three system calls.
# Sets `isolation`, `setenv` and `command` of start_process.
office_isolation() {
  local line
  isolation=()
  while IFS= read -r line; do isolation+=("$line"); done < <(hardening_base)
  # Its PID namespace holds only its own engines, and it has to see them to end what they leave behind.
  isolation+=(--property=ProtectProc=default --property=PrivateNetwork=yes --property=RestrictAddressFamilies=AF_UNIX
    "--property=SystemCallFilter=landlock_create_ruleset landlock_add_rule landlock_restrict_self"
    --property=MemoryMax=4G --property=MemorySwapMax=0
    "--property=BindReadOnlyPaths=$(binary_of office)" "--property=BindPaths=$MVP_RUN/office"
    # Its Word engine, where the image has it (src/office/src/engine.rs).
    --property=TemporaryFileSystem=/usr/local:ro
    "--property=BindReadOnlyPaths=$(readlink -f "$BUN"):/usr/local/bin/bun $MVP_TARGET/word/dist:/usr/local/lib/sunnycloud/word")
  [ -f "$MVP_TARGET/word/dist/main.js" ] || die "the Word engine is not built: $MVP_TARGET/word/dist is missing"
  setenv=()
  [ -x "$DECODER_INIT" ] || die "$DECODER_INIT is missing: the office process needs it as PID 1 (Docker's tini)"
  command=("$DECODER_INIT" -- env -i "SUNNYCLOUD_OFFICE_SOCKET=$SUNNYCLOUD_OFFICE_SOCKET" "${command[@]}")
}

# Starts one process under systemd --user, once. Restart=always with a delay that grows from 1 s to 5 s;
# systemd never resets the step counter while the unit lives (NRestarts only grows), so the cap is kept low: a
# decoder that ends after a hostile file is back within 5 s. StartLimitIntervalSec=0 so the unit is never given up. SIGTERM, then 60 s (the API's
# shutdown grace is 25 s) before SIGKILL on stop. Output is appended to the process log.
start_process() {
  local name="$1" var
  if unit_active "$name"; then
    log "$name already running (pid $(unit_property "$name" MainPID))"
    return 0
  fi
  # A unit left in the failed state keeps its name until it is cleared.
  [ "$(unit_property "$name" ActiveState)" = failed ] && userctl reset-failed "$(unit_of "$name")"
  local -a command=("$(binary_of "$name")")
  [ "$name" = api ] && command+=(serve)
  local -a setenv=("--setenv=PATH=$SUPERVISED_PATH")
  while IFS= read -r var; do
    setenv+=("--setenv=$var=${!var}")
  done < <(compgen -e | grep '^SUNNYCLOUD_')
  local entry
  while IFS= read -r entry; do
    [ -n "$entry" ] && setenv+=("--setenv=$entry")
  done < <(process_env "$name")
  local -a isolation=()
  case "$name" in
    decoder-*) decoder_isolation "$name" ;;
    office) office_isolation ;;
    *) service_isolation "$name" ;;
  esac
  systemd-run --user --quiet --unit="$(unit_of "$name")" --description="sunnycloud MVP $name" \
    --property=Restart=always --property=RestartSec=1 --property=RestartSteps=3 \
    --property=RestartMaxDelaySec=5 --property=StartLimitIntervalSec=0 --property=TimeoutStopSec=60 \
    --property="StandardOutput=append:$(log_file "$name")" --property="StandardError=append:$(log_file "$name")" \
    "${isolation[@]}" "${setenv[@]}" "${command[@]}"
  log "$name started under systemd --user as $(unit_of "$name") (log $(log_file "$name"))"
}

# Stops a supervised process and removes its unit; returns after the process is gone.
stop_process() {
  local name="$1"
  if ! unit_active "$name" && [ "$(unit_property "$name" LoadState)" = not-found ]; then
    log "$name not running"
    return 0
  fi
  userctl stop "$(unit_of "$name")"
  [ "$(unit_property "$name" ActiveState)" = failed ] && userctl reset-failed "$(unit_of "$name")"
  log "$name stopped"
}

# The /readyz URL of an ops listen address (`host:port`, or `:port` for every interface, the worker's form). A
# wildcard or empty host listens everywhere but is not a place to connect to, so it is probed on loopback.
ops_readyz_url() {
  local listen="$1" host port
  host="${listen%:*}"
  port="${listen##*:}"
  case "$host" in
    '' | 0.0.0.0) host=127.0.0.1 ;;
    '[::]') host='[::1]' ;;
  esac
  printf 'http://%s:%s/readyz' "$host" "$port"
}

# Waits until the URL answers 200 on a GET; $3 = one optional curl option (for example --insecure).
wait_http() {
  local label="$1" url="$2" waited=0
  while ! curl -fs ${3:+"$3"} --max-time 3 -o /dev/null "$url"; do
    waited=$((waited + 1))
    [ "$waited" -le 60 ] || die "$label did not answer 200 on $url within 60 s; see $MVP_RUN/*.log"
    sleep 1
  done
  log "$label is up ($url)"
}

# Publishes a built web folder as the live site (AZ-4443): copies it to a new releases/<utc stamp> folder next to
# the others, then points `current` at it with one rename, so Caddy never serves a half copy. Caddy mounts MVP_WEB
# and serves MVP_WEB/current (Caddyfile.mvp), so no restart is needed after the first mount. Keeps the newest
# WEB_RELEASES_KEPT releases; the one `current` points to is always the newest.
web_publish() {
  local source="$1" stamp release
  [ -f "$source/index.html" ] || die "$source has no index.html: not a web build"
  stamp="$(date -u +%Y%m%dT%H%M%SZ)"
  release="$MVP_WEB/releases/$stamp"
  [ ! -e "$release" ] || die "$release exists already: wait a second and run again"
  mkdir -p "$MVP_WEB/releases"
  mkdir "$release.partial"
  cp -a "$source/." "$release.partial/" || { rm -rf "$release.partial"; die "copy of $source failed"; }
  mv "$release.partial" "$release"
  ln -sfn "releases/$stamp" "$MVP_WEB/current.new"
  mv -T "$MVP_WEB/current.new" "$MVP_WEB/current"
  log "web: current -> releases/$stamp ($(find "$release" -type f | wc -l) files)"
  local old live
  live="$(readlink "$MVP_WEB/current")"
  while IFS= read -r old; do
    # never the release `current` points at, whatever the clock did to the stamps
    if [ "releases/${old##*/}" = "$live" ]; then continue; fi
    rm -rf "$old"
    log "web: removed old release ${old##*/}"
  done < <(find "$MVP_WEB/releases" -mindepth 1 -maxdepth 1 -type d ! -name '*.partial' | sort | head -n "-$WEB_RELEASES_KEPT")
}
