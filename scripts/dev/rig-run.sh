#!/usr/bin/env bash
# Runs a heavy command (tests, a debug build) on rig without overloading its UPS, which cuts the power of the whole
# server, the live site included (2026-12-23 and 2026-12-25). The command gets a CPU limit that starts low, rises only
# while the UPS load stays low, falls when it grows, and the command is killed near the overload or when the load
# cannot be read. The owner's limit for the whole server is 400 W (2026-12-25; the UPS gives 410 W at most, and its load
# is a percentage of that). The marks lie lower, because the reading is some seconds old. Temporary, until the server moves
# to a place with a better power supply.
# It also watches the heat: on 2026-12-25 processor 0 reached its critical 102 C while processor 1 stayed near 50 C. The
# command runs on the cooler processor only, gets less when that one warms up, and is killed before it is critical.
# usage: rig-run.sh COMMAND [ARG...]     RIG_CPU_MAX: the highest limit in percent of one core (default 1200)
# Exit code: the command's; 2 usage, no reading, or nothing started because the server is busy or hot; 75 killed by the guard.
set -euo pipefail

START=200 STEP=100 MAX="${RIG_CPU_MAX:-1200}"
FULL_WATTS=410
CALM=290 HIGH=330 KILL=375 TICK=3   # watts of the whole server
GPU_IDLE=60                         # above it another job has the graphics card, which can take 300 W at once
WARM=70 HOT=80 BURNING=92           # degrees C of the processor the command runs on
ANY_HOT=98                          # any processor: the command gets one core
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
# One line for each processor: its degrees and its number.
heat() {
  local label found=0
  for label in /sys/class/hwmon/hwmon*/temp*_label; do
    [[ "$(cat "$label" 2>/dev/null)" =~ ^Package\ id\ ([0-9]+)$ ]] || continue
    echo "$(($(cat "${label%_label}_input") / 1000)) ${BASH_REMATCH[1]}"
    found=1
  done
  [ "$found" = 1 ]
}
cpus_of() {
  local dir list=""
  for dir in /sys/devices/system/cpu/cpu[0-9]*; do
    [ "$(cat "$dir/topology/physical_package_id" 2>/dev/null)" = "$1" ] && list="$list,${dir##*/cpu}"
  done
  echo "${list#,}"
}
temps="$(heat)" || { echo "[rig-run] the processor heat cannot be read: nothing started" >&2; exit 2; }
read -r degrees package < <(sort -n <<<"$temps")
[ "$degrees" -lt "$WARM" ] || { echo "[rig-run] the cooler processor has $degrees C: nothing started" >&2; exit 2; }
hottest="$(sort -rn <<<"$temps" | awk 'NR == 1 { print $1 }')"
[ "$hottest" -lt "$BURNING" ] || { echo "[rig-run] another job has a processor at $hottest C: nothing started" >&2; exit 2; }
now="$(watts)" || { echo "[rig-run] the UPS load cannot be read: nothing started" >&2; exit 2; }
[ "$now" -lt "$CALM" ] || { echo "[rig-run] the server takes $now W already: nothing started" >&2; exit 2; }
if gpu_busy; then echo "[rig-run] a job runs on the graphics card: nothing started" >&2; exit 2; fi
echo "[rig-run] the server takes $now W; starting with $((START / 100)) cores on processor $package ($degrees C)" >&2

unit="rig-run-$$"
quota="$START"
systemd-run --user --scope --quiet --expand-environment=no --unit "$unit" -p CPUQuota="$quota%" -- taskset -c "$(cpus_of "$package")" "$@" </dev/null &
job=$!
trap 'systemctl --user kill "$unit.scope" 2>/dev/null || true' INT TERM
blind=0 peak="$now" top="$degrees" killed=0
while sleep "$TICK"; kill -0 "$job" 2>/dev/null; do
  if ! now="$(watts)" || ! temps="$(heat)"; then
    blind=$((blind + 1))
    [ "$blind" -lt 3 ] || { killed=1; echo "[rig-run] no UPS or heat reading: killed" >&2; }
  else
    blind=0
    [ "$now" -le "$peak" ] || peak="$now"
    degrees="$(awk -v p="$package" '$2 == p { print $1 }' <<<"$temps")"
    hottest="$(sort -rn <<<"$temps" | awk 'NR == 1 { print $1 }')"
    [ "$degrees" -le "$top" ] || top="$degrees"
    next="$quota"
    if [ "$now" -ge "$KILL" ]; then
      killed=1; echo "[rig-run] the server takes $now W: killed" >&2
    elif [ "$degrees" -ge "$BURNING" ]; then
      killed=1; echo "[rig-run] processor $package has $degrees C: killed" >&2
    elif gpu_busy || [ "$hottest" -ge "$ANY_HOT" ]; then
      next=100
    elif [ "$now" -ge "$HIGH" ] || [ "$degrees" -ge "$HOT" ]; then
      next=$((quota > 200 ? quota / 2 : 100))
    elif [ "$now" -lt "$CALM" ] && [ "$degrees" -lt "$WARM" ] && [ "$quota" -lt "$MAX" ]; then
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
echo "[rig-run] exit $code, at most $peak W and $top C, last CPU limit $quota %" >&2
exit "$code"
