#!/usr/bin/env bash
# Runs a heavy command (tests, a debug build) on rig without overloading its UPS, which cuts the power of the whole
# server, the live site included (2026-12-23 and 2026-12-25). The command gets a CPU limit that starts low, rises only
# while the UPS load stays low, falls when it grows, and the command is killed near the overload or when the load
# cannot be read.
# usage: rig-run.sh COMMAND [ARG...]     RIG_CPU_MAX: the highest limit in percent of one core (default 800)
# Exit code: the command's; 2 usage or no UPS reading; 75 killed by the guard.
set -euo pipefail

START=200 STEP=100 MAX="${RIG_CPU_MAX:-800}"
CALM=45 HIGH=55 KILL=70 TICK=3
[ $# -gt 0 ] || { echo "usage: rig-run.sh COMMAND [ARG...]" >&2; exit 2; }

load() { upsc eaton ups.load 2>/dev/null | grep -E '^[0-9]+$'; }
now="$(load)" || { echo "[rig-run] the UPS load cannot be read: nothing started" >&2; exit 2; }
[ "$now" -lt "$HIGH" ] || { echo "[rig-run] the UPS load is $now % already: nothing started" >&2; exit 2; }

unit="rig-run-$$"
quota="$START"
systemd-run --user --scope --quiet --unit "$unit" -p CPUQuota="$quota%" -- "$@" </dev/null &
job=$!
trap 'systemctl --user kill "$unit.scope" 2>/dev/null || true' INT TERM
blind=0 peak="$now" killed=0
while sleep "$TICK"; kill -0 "$job" 2>/dev/null; do
  if ! now="$(load)"; then
    blind=$((blind + 1))
    [ "$blind" -lt 3 ] || { killed=1; echo "[rig-run] no UPS reading: killed" >&2; }
  else
    blind=0
    [ "$now" -le "$peak" ] || peak="$now"
    next="$quota"
    if [ "$now" -ge "$KILL" ]; then
      killed=1; echo "[rig-run] UPS load $now %: killed" >&2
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
echo "[rig-run] exit $code, highest UPS load $peak %, last CPU limit $quota %" >&2
exit "$code"
