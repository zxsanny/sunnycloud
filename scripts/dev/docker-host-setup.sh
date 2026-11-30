#!/usr/bin/env bash
# One-time setup of zxstation's shared Docker daemon, so image builds stop failing with
# "parent snapshot ... does not exist" (gotcha _docs/gotchas/containerd-can-start-before-develop-is-mounted.md,
# operator need N3). Run as root:   sudo scripts/dev/docker-host-setup.sh [--restart]
#
# 1. Cleanup: frees space first: this repository's stale per-worker Rust build folders (src/target/w*), Docker's unused
#    build cache and dangling (untagged) images. Volumes and tagged images are never touched: they can hold other
#    projects' data.
# 2. BuildKit limits: writes builder.gc into the daemon config (keeps every other key), so BuildKit trims its cache
#    only when the cache passes MAX_USED or free disk falls under MIN_FREE, not whenever free space is under its
#    default of about 20 % of the disk (on /develop that default trimmed snapshots of builds still running).
# 3. Boot order: systemd drop-ins so containerd and docker start only after the file system of Docker's data root is
#    mounted (after a reboot on 2026-11-27 containerd ran on the empty mount point).
#
# Exit codes: 0 done (or dry run shown), 1 a step failed, 2 usage error.
set -euo pipefail

CONFIG=/etc/docker/daemon.json
SYSTEMD_DIR=/etc/systemd/system
RESERVED="${BUILDKIT_RESERVED:-20GB}"
MAX_USED="${BUILDKIT_MAX_USED:-150GB}"
MIN_FREE="${BUILDKIT_MIN_FREE:-50GB}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DRY_RUN=0
RESTART=0
CLEANUP=1

log() { printf '[docker-host-setup] %s\n' "$*"; }
fail() { printf '[docker-host-setup] FAILED: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<USAGE
usage: sudo scripts/dev/docker-host-setup.sh [--restart] [--no-cleanup] [--dry-run] [--config PATH] [--systemd-dir DIR]

  --restart      restart docker at the end so the BuildKit limits apply now (stops every running container on the
                 host, other projects' included: agree a time with them); without it they apply at the next restart
  --no-cleanup   skip step 1 (stale build folders, unused build cache, dangling images)
  --dry-run      print what would be removed and written; change nothing (no root needed)
  --config PATH  the daemon config to update (default $CONFIG)
  --systemd-dir  where the drop-ins go (default $SYSTEMD_DIR)

environment: BUILDKIT_RESERVED (default 20GB), BUILDKIT_MAX_USED (150GB), BUILDKIT_MIN_FREE (50GB)
USAGE
}

while [[ $# -gt 0 ]]; do
  if [[ "$1" == --restart ]]; then RESTART=1
  elif [[ "$1" == --no-cleanup ]]; then CLEANUP=0
  elif [[ "$1" == --dry-run ]]; then DRY_RUN=1
  elif [[ "$1" == --config && $# -ge 2 ]]; then CONFIG="$2"; shift
  elif [[ "$1" == --systemd-dir && $# -ge 2 ]]; then SYSTEMD_DIR="$2"; shift
  elif [[ "$1" == -h || "$1" == --help ]]; then usage; exit 0
  else usage >&2; exit 2
  fi
  shift
done

if [[ "$DRY_RUN" -eq 0 && "$(id -u)" -ne 0 ]]; then
  fail "run as root (sudo), or with --dry-run to see the changes"
fi
for tool in python3 findmnt df; do command -v "$tool" >/dev/null || fail "$tool is required"; done

# Docker's data root: from the config when it names one, else Docker's default.
data_root() {
  if [[ -s "$CONFIG" ]]; then
    python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("data-root") or "/var/lib/docker")' "$CONFIG"
  else
    printf '/var/lib/docker\n'
  fi
}
DATA_ROOT="$(data_root)" || fail "cannot read $CONFIG as JSON"
[[ -d "$DATA_ROOT" ]] || fail "Docker's data root $DATA_ROOT does not exist"
MOUNT="$(findmnt -n -o TARGET -T "$DATA_ROOT")" || fail "cannot find the mount of $DATA_ROOT"

free_report() { df -h --output=avail,size,pcent "$MOUNT" | tail -1 | awk -v m="$MOUNT" '{print m": "$1" free of "$2" ("$3" used)"}'; }

# --- 1. cleanup ---------------------------------------------------------------------------------------------------
if [[ "$CLEANUP" -eq 1 ]]; then
  log "before cleanup: $(free_report)"
  stale=()
  if [[ -d "$REPO_ROOT/src/target" ]]; then
    for dir in "$REPO_ROOT"/src/target/w[0-9]*; do [[ -e "$dir" ]] && stale+=("$dir"); done
  fi
  [[ -d "$REPO_ROOT/src/web/src/target" ]] && stale+=("$REPO_ROOT/src/web/src/target")
  if [[ ${#stale[@]} -eq 0 ]]; then
    log "no stale per-worker build folders in $REPO_ROOT"
  else
    for dir in "${stale[@]}"; do
      if [[ "$DRY_RUN" -eq 1 ]]; then log "would remove $dir ($(du -sh "$dir" | cut -f1))"
      else rm -rf -- "$dir" && log "removed $dir"
      fi
    done
  fi
  if command -v docker >/dev/null; then
    if [[ "$DRY_RUN" -eq 1 ]]; then
      log "would run: docker builder prune -a -f   ($(docker buildx du | awk '/^Reclaimable/{print $2}') reclaimable)"
      log "would run: docker image prune -f (dangling images only)"
    else
      docker builder prune -a -f | tail -1
      docker image prune -f | tail -1
    fi
  else
    log "docker CLI not found: build cache and images left as they are"
  fi
  log "after cleanup: $(free_report)"
fi

# --- 2. BuildKit limits in the daemon config ----------------------------------------------------------------------
merged="$(mktemp)"
trap 'rm -f "$merged"' EXIT
python3 - "$CONFIG" "$merged" "$RESERVED" "$MAX_USED" "$MIN_FREE" <<'PY'
import json, os, re, sys
config, out, reserved, max_used, min_free = sys.argv[1:6]
# `dockerd --validate` does not parse these sizes, so a typo would reach the daemon: check them here.
SIZE = re.compile(r"^[0-9]+(\.[0-9]+)?\s*(B|KB|MB|GB|TB|KiB|MiB|GiB|TiB)$", re.IGNORECASE)
for name, value in (("BUILDKIT_RESERVED", reserved), ("BUILDKIT_MAX_USED", max_used), ("BUILDKIT_MIN_FREE", min_free)):
    if not SIZE.match(value):
        sys.exit(f"[docker-host-setup] FAILED: {name}={value!r} is not a size such as 50GB")
current = {}
if os.path.exists(config) and os.path.getsize(config) > 0:
    with open(config) as f:
        current = json.load(f)
builder = current.setdefault("builder", {})
builder["gc"] = {
    "enabled": True,
    "defaultReservedSpace": reserved,
    "defaultMaxUsedSpace": max_used,
    "defaultMinFreeSpace": min_free,
}
with open(out, "w") as f:
    json.dump(current, f, indent=2)
    f.write("\n")
PY
if command -v dockerd >/dev/null; then
  if dockerd --validate --config-file "$merged" >/dev/null; then
    log "dockerd accepts the new config"
  else
    fail "dockerd refuses the new config (not written): $(dockerd --validate --config-file "$merged" 2>&1 | tail -1)"
  fi
else
  log "dockerd not found: the new config is not validated"
fi
if [[ -f "$CONFIG" ]] && cmp -s "$merged" "$CONFIG"; then
  log "$CONFIG already has these limits"
elif [[ "$DRY_RUN" -eq 1 ]]; then
  log "would write $CONFIG:"; cat "$merged"
else
  mkdir -p "$(dirname "$CONFIG")"
  if [[ -f "$CONFIG" ]]; then
    backup="$CONFIG.$(date -u +%Y%m%dT%H%M%SZ).bak"
    cp -p "$CONFIG" "$backup" && log "kept the old config as $backup"
  fi
  install -m 0644 "$merged" "$CONFIG"
  log "wrote $CONFIG (BuildKit: reserved $RESERVED, max used $MAX_USED, min free $MIN_FREE)"
fi

# --- 3. boot order: containerd and docker wait for the data root's file system -----------------------------------
dropin_text="# Written by sunnycloud scripts/dev/docker-host-setup.sh: start only after $MOUNT is mounted, so the daemon never
# runs on the empty mount point (gotcha containerd-can-start-before-develop-is-mounted).
[Unit]
RequiresMountsFor=$MOUNT
"
changed=0
for unit in containerd docker; do
  file="$SYSTEMD_DIR/$unit.service.d/10-requires-data-root-mount.conf"
  if [[ "$MOUNT" == / ]]; then log "data root is on /: no drop-in needed for $unit"; continue; fi
  if [[ -f "$file" ]] && [[ "$(cat "$file")" == "${dropin_text%$'\n'}" ]]; then
    log "$file already in place"
  elif [[ "$DRY_RUN" -eq 1 ]]; then
    log "would write $file (RequiresMountsFor=$MOUNT)"
  else
    mkdir -p "$(dirname "$file")"
    printf '%s' "$dropin_text" > "$file"
    chmod 0644 "$file"
    log "wrote $file"
    changed=1
  fi
done
if [[ "$changed" -eq 1 ]] && command -v systemctl >/dev/null; then systemctl daemon-reload && log "systemd reloaded"; fi

# --- restart and check ---------------------------------------------------------------------------------------------
if [[ "$DRY_RUN" -eq 1 ]]; then
  log "dry run: nothing changed"
  exit 0
fi
if [[ "$RESTART" -eq 1 ]]; then
  log "restarting docker (running containers stop)"
  systemctl restart docker
  if docker buildx inspect | grep -E "Min Free Space|Max Used Space|Reserved Space" | head -3; then
    log "done: BuildKit uses the new limits"
  else
    fail "docker restarted, but 'docker buildx inspect' shows no GC policy; check: docker buildx inspect"
  fi
else
  log "done: the BuildKit limits apply at docker's next restart (sudo systemctl restart docker, or rerun with --restart)"
fi
