#!/usr/bin/env bash
# The one command of the Account page (AZ-4757): asks which folder and how much space to lend, downloads the
# setup file from the same site and joins with it. The site hands this file out at /lend/lend.sh.
# Guide: _docs/04_deploy/lend_disk_space.md
#
# usage: SC_JOIN_CODE='<code>' bash -c "$(curl -fsSL https://SITE/lend/lend.sh)" lend https://SITE
# The code comes in the environment, not as an argument: other accounts of the computer can read arguments.
set -euo pipefail

# What always stays free on the disk for its owner, in GiB (`--keep-free` of storage-machine.sh).
KEEP_FREE=20

say() { printf '%s\n' "$*" >&2; }
fail() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
ask() { # ask QUESTION DEFAULT: the answer, or the default when it is empty
  local answer
  read -r -p "$1 [$2]: " answer || fail "no answer given"
  printf '%s\n' "${answer:-$2}"
}

check_computer() {
  [[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || fail "this needs a Linux computer with a 64-bit Intel or AMD processor"
  [[ "$(id -u)" != 0 ]] || fail "run it with your own account, not as root"
  command -v docker >/dev/null || fail "Docker is not installed: https://docs.docker.com/engine/install/"
  docker compose version >/dev/null || fail "Docker's compose plugin is missing: https://docs.docker.com/compose/install/linux/"
  docker info >/dev/null || fail "your account cannot use Docker (above). Usually: sudo usermod -aG docker $(id -un), then sign out and in"
}

choose_folder() {
  local folder
  folder="$(ask "Folder for the copies, new or empty, on the disk you lend" "$HOME/sunnycloud-lent")"
  folder="${folder/#\~\//$HOME/}"
  [[ "$folder" == /* ]] || fail "give the whole path, starting with /"
  mkdir -p -- "$folder" || fail "cannot create it. Try: sudo install -d -o $(id -un) '$folder', then run the command again"
  printf '%s\n' "$folder"
}

choose_limit() { # choose_limit FOLDER
  local free usable disk limit
  free="$(df -BG --output=avail "$1" | tail -n 1 | tr -dc 0-9)"
  disk="$(df --output=target "$1" | tail -n 1)"
  say "That folder is on the disk mounted at $disk, with $free GiB free."
  usable=$(( free - KEEP_FREE ))
  (( usable >= 1 )) || fail "$KEEP_FREE GiB of it always stay free for you, so there is nothing to lend; choose another disk"
  say "$KEEP_FREE GiB of it always stay free for you, so up to $usable GiB can be lent."
  limit="$(ask "Most space to lend, in GiB" "$(( (usable + 1) / 2 ))")"
  limit="${limit// /}"
  [[ "$limit" =~ ^[0-9]+$ ]] && limit+=GiB
  printf '%s\n' "$limit"
}

main() {
  local site="${1:-}" folder limit
  [[ "$site" =~ ^https?://[^/[:space:]]+$ && -n "${SC_JOIN_CODE:-}" ]] || fail "copy the whole command from your Account page"
  check_computer
  folder="$(choose_folder)"
  limit="$(choose_limit "$folder")"
  work="$(mktemp -d)"
  trap 'rm -rf -- "$work"' EXIT # not local: the trap runs after this function
  say "Downloading the program..."
  curl -f#SL "$site/lend/sunnycloud-storage-machine.tar.gz" -o "$work/setup.tar.gz" || fail "the download failed; run the command again"
  tar -xzf "$work/setup.tar.gz" -C "$work"
  "$work/sunnycloud-storage-machine/storage-machine.sh" join --folder "$folder" --limit "$limit" --keep-free "${KEEP_FREE}GiB" --server "$site"
}

main "$@"
