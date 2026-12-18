#!/usr/bin/env bash
# AZ-4517: installs a data server (ADR-019) on a Linux machine, under its own system account and that account's rootless
# Docker engine (D10), started at boot with nobody logged in. Run as root from a checkout of the release the main server
# runs. Guide and the root steps that come first: _docs/04_deploy/data_server_install.md.
#
# usage: data-server.sh install SHA VERSION   ask the questions (the disk or folder and the space, the main server's web
#                                             address, an optional private address, the join code), build the image of
#                                             commit SHA as release VERSION, start, wait for the join, run the check.
#                                             Run again after a revoke or a restore of an older main database: the folder,
#                                             space and addresses are kept and only a new join code is asked.
#        data-server.sh update SHA VERSION    build the image of another release and restart on it
#        data-server.sh check                 the completeness check (`sunnycloud data-server check`)
#        data-server.sh uninstall             stop and remove the unit and the container; the account, its folders and
#                                             the copied files stay (removing them is the owner's decision)
# Environment: SC_DS_ACCOUNT (sunnycloud-data), SC_DS_HOME (/var/lib/sunnycloud-data), SC_DS_JOIN_WAIT (180 seconds).
# Exit codes: 0 done, 1 a step failed or the check found something missing, 2 usage.
set -euo pipefail

ACCOUNT="${SC_DS_ACCOUNT:-sunnycloud-data}"
HOME_DIR="${SC_DS_HOME:-/var/lib/sunnycloud-data}"
JOIN_WAIT="${SC_DS_JOIN_WAIT:-180}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ROOT_DIR="$HOME_DIR/root"
FILES_IN_CONTAINER=/srv/sunnycloud-files
UNIT=sunnycloud-data-server.service
# The image's `postgres` user; with a rootless engine it is the host uid <first subordinate uid> + 998.
CONTAINER_UID=999

# Messages go to stderr: several functions print their one result on stdout for the caller to capture.
log() { printf '[data-server] %s\n' "$*" >&2; }
fail() { printf '[data-server] ERROR: %s\n' "$*" >&2; exit "${2:-1}"; }
usage() { sed -n '5,17p' "${BASH_SOURCE[0]}" >&2; exit 2; }

account_uid() { id -u "$ACCOUNT"; }

# Runs a command as the data server's account, against its own rootless engine; never reads stdin.
as_account() {
  local uid
  uid="$(account_uid)"
  runuser -u "$ACCOUNT" -- env HOME="$HOME_DIR" XDG_RUNTIME_DIR="/run/user/$uid" \
    DOCKER_HOST="unix:///run/user/$uid/docker.sock" "$@" </dev/null
}

user_systemctl() { systemctl --user -M "$ACCOUNT@" "$@" </dev/null; }

require_root() { [[ "$(id -u)" == 0 ]] || fail "run as root (sudo); the questions and the join code are asked here" 2; }

require_tools() {
  local missing=() tool
  for tool in docker newuidmap newgidmap rootlesskit dockerd-rootless-setuptool.sh findmnt git runuser loginctl; do
    command -v "$tool" >/dev/null || missing+=("$tool")
  done
  [[ ${#missing[@]} == 0 ]] || fail "missing: ${missing[*]} (root steps in _docs/04_deploy/data_server_install.md)"
}

# The first uid of the account's subordinate range; one is added past every existing range when it has none.
subordinate_start() {
  local file="$1" start end_max=99999 line name first count
  start="$(awk -F: -v a="$ACCOUNT" '$1 == a { print $2; exit }' "$file")"
  if [[ -z "$start" ]]; then
    while IFS=: read -r name first count || [[ -n "${name:-}" ]]; do
      [[ -n "${count:-}" ]] || continue
      if (( first + count - 1 > end_max )); then end_max=$(( first + count - 1 )); fi
    done <"$file"
    start=$(( end_max + 1 ))
    line="$start-$(( start + 65535 ))"
    if [[ "$file" == /etc/subuid ]]; then usermod --add-subuids "$line" "$ACCOUNT"; else usermod --add-subgids "$line" "$ACCOUNT"; fi
  fi
  printf '%s\n' "$start"
}

ensure_account() {
  if ! id "$ACCOUNT" >/dev/null 2>&1; then
    log "creating the system account $ACCOUNT (home $HOME_DIR, no login shell, no sudo, no groups)"
    useradd --system --create-home --home-dir "$HOME_DIR" --shell /usr/sbin/nologin "$ACCOUNT"
  fi
  chmod 0700 "$HOME_DIR"
  for group in docker lxd sudo wheel adm; do
    if id -nG "$ACCOUNT" | tr ' ' '\n' | grep -qx "$group"; then
      fail "$ACCOUNT is in the group $group; remove it (it would be root in practice, D10)"
    fi
  done
  subordinate_start /etc/subuid >/dev/null
  subordinate_start /etc/subgid >/dev/null
  loginctl enable-linger "$ACCOUNT"
  systemctl start "user@$(account_uid).service"
  if [[ ! -f "$HOME_DIR/.config/systemd/user/docker.service" ]]; then
    log "setting up the rootless Docker engine of $ACCOUNT"
    as_account dockerd-rootless-setuptool.sh install
  fi
  user_systemctl enable --now docker.service
}

# The host uid and gid the container's `postgres` user runs as.
mapped_owner() {
  local uid_start gid_start
  uid_start="$(subordinate_start /etc/subuid)"
  gid_start="$(subordinate_start /etc/subgid)"
  printf '%s:%s\n' $(( uid_start + CONTAINER_UID - 1 )) $(( gid_start + CONTAINER_UID - 1 ))
}

setting() { [[ -f "$HOME_DIR/.env" ]] && sed -n "s/^$1=//p" "$HOME_DIR/.env" | tail -n 1; }

# Refuses a folder that is missing, not writable, not on a mounted disk, or on the disk that holds the keys (AC-1).
check_files_folder() {
  local folder="$1" mount home_device folder_device options
  [[ "$folder" == /* ]] || fail "give an absolute path: $folder"
  [[ -d "$folder" ]] || fail "the folder $folder does not exist"
  mount="$(findmnt -no TARGET -T "$folder")"
  [[ -n "$mount" && "$mount" != / ]] || fail "$folder is not on a mounted disk of its own (it is on the system disk)"
  options="$(findmnt -no OPTIONS -T "$folder")"
  [[ ",$options," != *,ro,* ]] || fail "$folder is on a disk mounted read-only"
  folder_device="$(stat -c %d "$folder")"
  home_device="$(stat -c %d "$HOME_DIR")"
  [[ "$folder_device" != "$home_device" ]] || fail "$folder is on the disk that holds the keys ($HOME_DIR); use another disk"
  local probe
  probe="$(mktemp -p "$folder" .sunnycloud-write-test.XXXXXX)" || fail "$folder is not writable"
  rm -f -- "$probe"
  printf '%s\n' "$mount"
}

ask() { # ask PROMPT DEFAULT: the answer, or DEFAULT on Enter
  local answer
  read -r -p "$1${2:+ [$2]}: " answer
  printf '%s\n' "${answer:-$2}"
}

write_settings() {
  local files="$1" space="$2" web="$3" private="$4" tag="$5" owner="$6"
  umask 077
  printf 'SC_DS_TAG=%s\nSC_DS_ROOT=%s\nSC_DS_FILES=%s\nSC_DS_SPACE=%s\nSC_DS_WEB_URL=%s\nSC_DS_PRIVATE_URL=%s\n' \
    "$tag" "$ROOT_DIR" "$files" "$space" "$web" "$private" >"$HOME_DIR/.env"
  # One address key: the private path when given, the web address otherwise (AC-6, D8).
  printf 'SUNNYCLOUD_DATA_SERVER_MAIN_URL=%s\nSUNNYCLOUD_BLOB_ROOT=%s\nSUNNYCLOUD_DATA_SERVER_SPACE_LIMIT=%s\n' \
    "${private:-$web}" "$FILES_IN_CONTAINER" "$space" >"$HOME_DIR/data-server.env"
  cp "$REPO_ROOT/deploy/data-server/compose.yml" "$HOME_DIR/compose.yml"
  chown "$ACCOUNT:" "$HOME_DIR/.env" "$HOME_DIR/data-server.env" "$HOME_DIR/compose.yml"
  install -d -m 0700 -o "${owner%:*}" -g "${owner#*:}" "$ROOT_DIR"
  chown "$owner" "$files"
  chmod 0700 "$files"
}

install_unit() {
  local mount="$1" dir="$HOME_DIR/.config/systemd/user"
  install -d -o "$ACCOUNT" -g "$ACCOUNT" -m 0700 "$dir"
  sed -e "s|@FILES_MOUNT@|$mount|" -e "s|@HOME@|$HOME_DIR|" \
    "$REPO_ROOT/deploy/data-server/$UNIT" >"$dir/$UNIT"
  chown "$ACCOUNT:" "$dir/$UNIT"
  user_systemctl daemon-reload
  user_systemctl enable "$UNIT"
}

build_image() {
  local sha="$1" version="$2" tag build="$HOME_DIR/build"
  git -C "$REPO_ROOT" cat-file -e "$sha^{commit}" || fail "commit $sha is not in $REPO_ROOT"
  tag="${sha:0:12}"
  if as_account docker image inspect "sunnycloud-data-server:$tag" >/dev/null; then
    log "image sunnycloud-data-server:$tag is already built"
  else
    log "building sunnycloud-data-server:$tag (release $version) with $ACCOUNT's engine; the first build compiles Rust for a while"
    rm -rf -- "$build"
    install -d -o "$ACCOUNT" -g "$ACCOUNT" -m 0700 "$build"
    git -C "$REPO_ROOT" archive "$sha" | runuser -u "$ACCOUNT" -- tar -x -C "$build"
    as_account docker build --target data-server --build-arg "VERSION=$version" --build-arg "REVISION=$sha" \
      -t "sunnycloud-data-server:$tag" -f "$build/deploy/docker/api.Dockerfile" "$build" >&2
    rm -rf -- "$build"
  fi
  printf '%s\n' "$tag"
}

check() {
  log "completeness check"
  if as_account docker compose -f "$HOME_DIR/compose.yml" --project-directory "$HOME_DIR" \
      run --rm --no-deps data-server data-server check; then
    log "nothing missing"
  else
    fail "the check lists what is missing (above)"
  fi
}

install_command() {
  local sha="$1" version="$2" files space web private code mount owner tag waited=0
  require_root
  require_tools
  ensure_account
  files="$(setting SC_DS_FILES || true)"
  space="$(setting SC_DS_SPACE || true)"
  web="$(setting SC_DS_WEB_URL || true)"
  private="$(setting SC_DS_PRIVATE_URL || true)"
  if [[ -n "$files" ]]; then
    log "keeping the earlier answers: files in $files, space $space, main server ${private:-$web}"
  else
    files="$(ask "Folder on the file disk for the copies (an existing folder on a mounted disk)" "")"
    space="$(ask "Space the data server may use, e.g. 1500GiB" "")"
    [[ "$space" =~ ^[0-9]+(GiB|TiB)$ ]] || fail "give the space as a number with GiB or TiB, e.g. 1500GiB" 2
    web="$(ask "The main server's web address" "https://drive.zxsanny.com")"
    private="$(ask "A private address of the main server to use instead (Enter for none)" "")"
    # Nothing already on the disk is touched or re-owned (N7): the copies get a folder of their own.
    [[ -z "$(find "$files" -mindepth 1 -maxdepth 1 -print -quit)" ]] || fail "$files is not empty; give a new, empty folder"
  fi
  mount="$(check_files_folder "$files")"
  read -r -s -p "Join code from the admin page (Data servers tab; not shown): " code
  printf '\n'
  [[ -n "$code" ]] || fail "no join code given" 2
  owner="$(mapped_owner)"
  tag="$(build_image "$sha" "$version")"
  user_systemctl stop "$UNIT" || true
  write_settings "$files" "$space" "$web" "$private" "$tag" "$owner"
  # The release reads the code at its first start and removes it once used (D9).
  ( umask 077; printf '%s' "$code" >"$ROOT_DIR/join-code" )
  code=""
  chown "$owner" "$ROOT_DIR/join-code"
  install_unit "$mount"
  user_systemctl start "$UNIT"
  log "started; waiting up to $JOIN_WAIT s for the join"
  while [[ -e "$ROOT_DIR/join-code" ]]; do
    (( waited < JOIN_WAIT )) || fail "the join code was not used; see: journalctl --user -M $ACCOUNT@ -u $UNIT"
    sleep 5
    waited=$(( waited + 5 ))
  done
  log "joined"
  check
}

update_command() {
  local sha="$1" version="$2" tag
  require_root
  [[ -f "$HOME_DIR/.env" ]] || fail "not installed; run install first"
  tag="$(build_image "$sha" "$version")"
  sed -i "s/^SC_DS_TAG=.*/SC_DS_TAG=$tag/" "$HOME_DIR/.env"
  user_systemctl restart "$UNIT"
  log "running release $version ($tag)"
}

uninstall_command() {
  require_root
  user_systemctl disable --now "$UNIT" || true
  if [[ -f "$HOME_DIR/compose.yml" ]]; then
    as_account docker compose -f "$HOME_DIR/compose.yml" --project-directory "$HOME_DIR" down
  fi
  rm -f -- "$HOME_DIR/.config/systemd/user/$UNIT"
  user_systemctl daemon-reload
  log "removed the unit and the container; kept: the account $ACCOUNT, $HOME_DIR (keys, token, database copy) and the files folder"
  log "revoke this data server on the admin page; delete those folders only when the owner says so"
}

command="${1:-}"
case "$command" in
  install) [[ $# == 3 ]] || usage; install_command "$2" "$3" ;;
  update) [[ $# == 3 ]] || usage; update_command "$2" "$3" ;;
  check) [[ $# == 1 ]] || usage; require_root; check ;;
  uninstall) [[ $# == 1 ]] || usage; uninstall_command ;;
  *) usage ;;
esac
