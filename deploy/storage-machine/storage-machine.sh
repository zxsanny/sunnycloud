#!/usr/bin/env bash
# AZ-4743: lends this Linux computer's disk space to a Sunnycloud server. The files that arrive are encrypted and cannot
# be read here. Needs Docker with the compose plugin and an account that may use it; not root.
# Guide: _docs/04_deploy/lend_disk_space.md
#
# usage: storage-machine.sh pack IMAGE OUT.tar.gz   on the server's side: one file with the program and this script
#        storage-machine.sh join --folder DIR --limit SIZE [--keep-free SIZE] [--server URL]
#                                                   asks the join code and starts; SIZE is a number with GiB or TiB
#                                                   (--keep-free is 20GiB when not given); lend.sh gives the code in
#                                                   SC_JOIN_CODE and then nothing is asked
#        storage-machine.sh status DIR              whether it runs, and its last messages
#        storage-machine.sh limit DIR SIZE          change the limit
#        storage-machine.sh update DIR              after unpacking a newer file: run its version
#        storage-machine.sh stop DIR                stop it; the copies stay (remove the computer on the Account page
#                                                   first, wait for `status` to say "removed", to have them erased)
# Exit codes: 0 done, 1 failed, 2 usage.
set -euo pipefail

NAME=sunnycloud-storage-machine
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SERVER=https://drive.zxsanny.com
JOIN_WAIT=60

log() { printf '%s\n' "$*" >&2; }
fail() { printf 'ERROR: %s\n' "$*" >&2; exit "${2:-1}"; }
usage() { sed -n '6,19p' "${BASH_SOURCE[0]}" >&2; exit 2; }

is_size() { [[ "$1" =~ ^[1-9][0-9]*(GiB|TiB)$ ]] || fail "give a size as a number with GiB or TiB, e.g. 500GiB: $1" 2; }

in_compose() {
  local folder="$1"
  shift
  [[ -f "$folder/setup/compose.yml" ]] || fail "nothing is installed in $folder"
  docker compose --project-directory "$folder/setup" -f "$folder/setup/compose.yml" "$@" </dev/null
}

absolute() { (cd "$1" 2>/dev/null && pwd) || fail "the folder $1 does not exist"; }

pack() {
  local image="$1" out="$2" tag
  tag="$(docker image inspect --format '{{.Id}}' "$image")" || fail "no image $image here"
  tag="${tag#sha256:}"
  tag="${tag:0:12}"
  docker tag "$image" "$NAME:$tag"
  work="$(mktemp -d)"
  trap 'rm -rf -- "$work"' EXIT # not local: the trap runs after this function
  mkdir "$work/sunnycloud-storage-machine"
  cp "$HERE/compose.yml" "$HERE/storage-machine.sh" "$work/sunnycloud-storage-machine/"
  printf '%s\n' "$tag" >"$work/sunnycloud-storage-machine/image.tag"
  docker save "$NAME:$tag" -o "$work/sunnycloud-storage-machine/image.tar"
  tar -czf "$out" -C "$work" sunnycloud-storage-machine
  log "written: $out"
}

# The version of the program that came with this script; it is loaded when it came too.
load_image() {
  [[ -f "$HERE/image.tag" ]] || fail "image.tag is missing: unpack the whole file and run the script from there"
  local tag
  tag="$(<"$HERE/image.tag")"
  if [[ -f "$HERE/image.tar" ]]; then docker load -i "$HERE/image.tar" >&2; fi
  docker image inspect "$NAME:$tag" >/dev/null || fail "the program $NAME:$tag could not be loaded"
  printf '%s\n' "$tag"
}

join() {
  local folder="" limit="" keep=20GiB tag code waited=0
  while [[ $# -gt 0 ]]; do
    [[ $# -ge 2 ]] || usage
    case "$1" in
      --folder) folder="$2" ;;
      --limit) limit="$2" ;;
      --keep-free) keep="$2" ;;
      --server) SERVER="$2" ;;
      *) usage ;;
    esac
    shift 2
  done
  [[ -n "$folder" && -n "$limit" ]] || usage
  is_size "$limit"
  is_size "$keep"
  [[ "$(id -u)" != 0 ]] || fail "run it with your own account, not as root" 2
  docker compose version >/dev/null || fail "Docker with the compose plugin is needed"
  folder="$(absolute "$folder")"
  # A folder with other things in it is never used; one of an earlier join is.
  if [[ ! -f "$folder/setup/compose.yml" && -n "$(find "$folder" -mindepth 1 -maxdepth 1 -print -quit)" ]]; then
    fail "$folder is not empty; give a new, empty folder"
  fi
  [[ -w "$folder" ]] || fail "$folder is not writable for $(id -un)"
  code="${SC_JOIN_CODE:-}"
  unset SC_JOIN_CODE
  if [[ -z "$code" ]]; then
    read -r -s -p "Join code from your Account page (not shown): " code
    printf '\n' >&2
  fi
  [[ -n "$code" ]] || fail "no join code given" 2
  tag="$(load_image)"
  umask 077
  mkdir -p "$folder/setup"
  cp "$HERE/compose.yml" "$folder/setup/compose.yml"
  if [[ "$HERE" != "$folder/setup" ]]; then cp "$HERE/storage-machine.sh" "$folder/setup/"; fi
  printf 'SC_SM_TAG=%s\nSC_SM_USER=%s\nSC_SM_SERVER=%s\nSC_SM_LIMIT=%s\nSC_SM_KEEP_FREE=%s\nSC_SM_FOLDER=%s\n' \
    "$tag" "$(id -u):$(id -g)" "$SERVER" "$limit" "$keep" "$folder" >"$folder/setup/.env"
  in_compose "$folder" down
  # The program reads the code once and removes it.
  printf '%s' "$code" >"$folder/join-code"
  code=""
  in_compose "$folder" up -d
  while [[ -e "$folder/join-code" ]]; do
    # A refused code stays refused: no need to wait the time out. Anything else may pass, so the program tries again.
    if (( waited >= JOIN_WAIT )) || in_compose "$folder" logs 2>&1 | grep -c "refused the join code" >/dev/null; then
      in_compose "$folder" logs --tail 5
      in_compose "$folder" down
      rm -f -- "$folder/join-code"
      fail "it did not join (above); get a new code on your Account page and run this again"
    fi
    sleep 2
    waited=$(( waited + 2 ))
  done
  log "Joined. This computer now keeps up to $limit of encrypted copies in $folder and starts by itself."
  log "To look at it later: $folder/setup/storage-machine.sh status $folder"
}

set_value() { sed -i "s|^$2=.*|$2=$3|" "$1/setup/.env"; }

status() {
  in_compose "$1" ps -a
  in_compose "$1" logs --tail 10
  if [[ ! -e "$1/token" ]]; then log "removed: this computer keeps no copies any more"; fi
}

command="${1:-}"
[[ $# == 0 ]] || shift
case "$command" in
  pack) [[ $# == 2 ]] || usage; pack "$1" "$2" ;;
  join) join "$@" ;;
  status) [[ $# == 1 ]] || usage; status "$(absolute "$1")" ;;
  limit)
    [[ $# == 2 ]] || usage
    is_size "$2"
    folder="$(absolute "$1")"
    set_value "$folder" SC_SM_LIMIT "$2"
    in_compose "$folder" up -d
    ;;
  update)
    [[ $# == 1 ]] || usage
    folder="$(absolute "$1")"
    tag="$(load_image)"
    cp "$HERE/compose.yml" "$folder/setup/compose.yml"
    cp "$HERE/storage-machine.sh" "$folder/setup/"
    set_value "$folder" SC_SM_TAG "$tag"
    in_compose "$folder" up -d
    ;;
  stop) [[ $# == 1 ]] || usage; in_compose "$(absolute "$1")" down ;;
  *) usage ;;
esac
