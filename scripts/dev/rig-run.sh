#!/usr/bin/env bash
# Runs a heavy command (tests, a debug build) on rig without overloading its UPS, which cuts the power of the whole
# server, the live site included (2026-12-23 and 2026-12-25). The command gets a CPU limit that starts low, rises only
# while the UPS load stays low, falls when it grows, and the command is killed near the overload or when the load
# cannot be read. The owner's limit for the whole server is 400 W (2026-12-25; the UPS gives 410 W at most, and its load
# is a percentage of that). The marks lie lower, because the reading is some seconds old. Temporary, until the server moves
# to a place with a better power supply.
# usage: rig-run.sh COMMAND [ARG...]     RIG_CPU_MAX: the highest limit in percent of one core (default 1200)
# Exit code: the command's; 2 usage or no UPS reading; 75 killed by the guard.
set -euo pipefail

START=200 STEP=100 MAX="${RIG_CPU_MAX:-1200}"
FULL_WATTS=410
CALM=290 HIGH=330 KILL=375 TICK=3   # watts of the whole server
GPU_IDLE=60                         # above it another job has the graphics card, which can take 300 W at once
[ $# -gt 0 ] || { echo "usage: rig-run.sh COMMAND [ARG...]" >&2; exit 2; }

watts() {
  local percent
  percent="$(upsc eaton ups.load 2>/dev/null | grep -E '^[0-9]+$')" || return 1
  echo $((percent * FULL_WATTS / 100))
}
gpu_busy() {
  local draw
  draw="$(nvidia-smi --query-gpu=power.draw --format=csv,noheader,nounits 2>/dev/null | cut -d. -f1)"
  [[ "$draw" =~ ^[0-9]+$ ]] && [ "$draw" -gt "$GPU_IDLE" ]
}
now="$(watts)" || { echo "[rig-run] the UPS load cannot be read: nothing started" >&2; exit 2; }
[ "$now" -lt "$CALM" ] || { echo "[rig-run] the server takes $now W already: nothing started" >&2; exit 2; }
if gpu_busy; then echo "[rig-run] a job runs on the graphics card: nothing started" >&2; exit 2; fi
echo "[rig-run] the server takes $now W; starting with $((START / 100)) cores" >&2

unit="rig-run-$$"
quota="$START"
systemd-run --user --scope --quiet --unit "$unit" -p CPUQuota="$quota%" -- "$@" </dev/null &
job=$!
trap 'systemctl --user kill "$unit.scope" 2>/dev/null || true' INT TERM
blind=0 peak="$now" killed=0
while sleep "$TICK"; kill -0 "$job" 2>/dev/null; do
  if ! now="$(watts)"; then
    blind=$((blind + 1))
    [ "$blind" -lt 3 ] || { killed=1; echo "[rig-run] no UPS reading: killed" >&2; }
  else
    blind=0
    [ "$now" -le "$peak" ] || peak="$now"
    next="$quota"
    if [ "$now" -ge "$KILL" ]; then
      killed=1; echo "[rig-run] the server takes $now W: killed" >&2
    elif gpu_busy; then
      next=100
    elif [ "$now" -ge "$HIGH" ]; then
      next=$((quota > 200 ? quota / 2 : 100))
    elif [ "$now" -lt "$CALM" ] && [ "$quota" -lt "$MAX" ]; then
      next=$((quota + STEP))
    fi
    if [ "$next" != "$quota" ]; then
      quota="$next"
      systemctl --user set-property --runtime "$unit.scope" CPUQuota="$quota%" 2>/dev/null || true
    fi
  fi
  if [ "$killed" = 1 ]; then
    systemctl --user kill --signal=KILL "$unit.scope" 2>/dev/null || true
    break
  fi
done
code=0
wait "$job" || code=$?
[ "$killed" = 0 ] || code=75
echo "[rig-run] exit $code, at most $peak W, last CPU limit $quota %" >&2
exit "$code"
