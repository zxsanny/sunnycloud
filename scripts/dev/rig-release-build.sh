#!/usr/bin/env bash
# Builds the api image of one commit on rig without overloading its UPS or its processors (rig_runbook.md, "Build on rig
# under a CPU limit"): a builder of its own on the per-user Docker engine, held to processor 1 and to a CPU limit that follows
# the server's power and heat. It waits for two quiet minutes, slows down or freezes beside other jobs, and stops at the marks.
# usage: rig-release-build.sh CONTEXT SHA COMMIT_TIME LOG     CONTEXT: an unpacked `git archive` of SHA; run it detached
# Exit code: the build's; 2 nothing built; 75 stopped by the guard (run it again: finished layers stay in the stopped builder).
set -uo pipefail
B="$1"; SHA="$2"; TS="$3"; LOG="$4"; NAME="sc-release-${SHA:0:8}"; C="buildx_buildkit_${NAME}0"
export DOCKER_HOST=unix:///run/user/1000/docker.sock
CALM=290 HIGH=330 KILL=375 MAX=500
watts(){ local p; p="$(upsc eaton ups.load 2>/dev/null </dev/null|grep -E '^[0-9]+$')"||return 1; echo $((p*410/100)); }
gpu(){ local g; g="$(nvidia-smi --query-gpu=power.draw --format=csv,noheader,nounits </dev/null 2>/dev/null|cut -d. -f1)"; [[ "$g" =~ ^[0-9]+$ ]]&&echo "$g"; }
hot(){ local l m=0 t; for l in /sys/class/hwmon/hwmon*/temp*_label; do [[ "$(cat "$l" 2>/dev/null)" == Package* ]]||continue; t=$(($(cat "${l%_label}_input")/1000)); [ $t -gt $m ]&&m=$t; done; [ $m -gt 0 ]&&echo $m; }
own(){ local l; for l in /sys/class/hwmon/hwmon*/temp*_label; do [ "$(cat "$l" 2>/dev/null)" = "Package id 1" ]&&echo $(($(cat "${l%_label}_input")/1000)); done; return 0; }
cap(){ docker update --cpu-period 100000 --cpu-quota $(($1*1000)) "$C" </dev/null >/dev/null; }
pin(){ local f p; for f in $(find "$CG" -name cgroup.procs 2>/dev/null); do while read -r p; do taskset -acp 8-15,24-31 "$p" >/dev/null 2>&1; done <"$f"; done; }
ci(){ pgrep -fc '[/]woodpecker/src' ; }
calm=0; for i in $(seq 4320); do
  w="$(watts)"&&g="$(gpu)"&&h="$(hot)"||{ calm=0; sleep 10; continue; }
  c="$(ci)"; if [ "$c" = 0 ]&&[ $w -lt 200 ]&&[ $g -lt 45 ]&&[ $h -lt 90 ]; then calm=$((calm+1)); else calm=0; fi
  [ $((i%30)) = 0 ]&&echo "$(date +%T) waiting for quiet ($calm of 12): $w W, card $g W, $h C, $c CI processes"
  [ $calm -ge 12 ]&&break; sleep 10; done
[ $calm -ge 12 ]||{ echo "END exit=2 never quiet in 12 hours: nothing started"; exit 2; }
echo "$(date +%T) quiet: starting"
docker buildx inspect $NAME </dev/null >/dev/null 2>&1||docker buildx create --name $NAME --driver docker-container --driver-opt cpu-period=100000 --driver-opt cpu-quota=200000 </dev/null||exit 1
docker buildx inspect --bootstrap $NAME </dev/null|grep Status||exit 1
cap 200
end(){ docker buildx rm --force $NAME </dev/null; }
[ "$(docker exec "$C" cat /sys/fs/cgroup/cpu.max </dev/null)" = "200000 100000" ]||{ echo "END exit=2 the CPU limit does not hold: nothing built"; end; exit 2; }
CG="$(find /sys/fs/cgroup/user.slice -maxdepth 8 -type d -name "docker-$(docker inspect -f '{{.Id}}' "$C" </dev/null).scope" 2>/dev/null|head -1)"
[ -n "$CG" ]||{ echo "END exit=2 the builder's cgroup was not found: nothing built"; end; exit 2; }
pin; cd "$B"||exit 1; t0="$(date +%s)"
export RIG_TAG="${SHA:0:12}" RIG_REVISION="$SHA" RIG_BUILD_TIMESTAMP="$TS" RIG_BUILD_DATE="$(date -u -d "@$TS" +%Y%m%d)"
docker compose --progress plain --env-file deploy/rig/rig.env.example -f deploy/compose.yml -f deploy/rig/compose.rig.yml build --builder $NAME api </dev/null >"$LOG" 2>&1 &
job=$!; q=200; peak=0; top=0; blind=0; killed=0; n=0
while sleep 2; kill -0 $job 2>/dev/null; do
  n=$((n+1)); next=$q; pin
  if ! w="$(watts)"||! h="$(hot)"||! o="$(own)"||[ -z "$o" ]; then blind=$((blind+1)); [ $blind -lt 3 ]||killed=1
  else blind=0; g="$(gpu||echo 999)"; [ $w -gt $peak ]&&peak=$w; [ $h -gt $top ]&&top=$h
    if [ $q -le 5 ]&&[ $o -lt 98 ]&&[ $w -ge $HIGH ]; then
      docker pause "$C" </dev/null >/dev/null; f0=$(date +%s); echo "$(date +%T) frozen: $w W from other jobs"; k=0
      while [ $k -lt 10 ]; do sleep 3; v="$(watts||echo 999)"; e="$(gpu||echo 999)"; if [ "$v" -lt $CALM ]&&[ "$e" -lt 60 ]; then k=$((k+1)); else k=0; fi; done
      docker unpause "$C" </dev/null >/dev/null; echo "$(date +%T) goes on after $(($(date +%s)-f0))s"; continue
    elif [ $w -ge $KILL ]||[ $o -ge 98 ]; then killed=1
    elif [ $g -ge 60 ]||[ $h -ge 95 ]; then next=5
    elif [ $w -ge $HIGH ]||[ $h -ge 88 ]; then next=$((q>200?q/2:100))
    elif [ $w -lt $CALM ]&&[ $h -lt 85 ]&&[ $q -lt $MAX ]; then next=$((q<100?100:q+100)); fi; fi
  if [ $killed = 1 ]; then docker pause "$C" </dev/null >/dev/null; echo "STOPPED at $w W, $h C"; kill $job; docker unpause "$C" </dev/null >/dev/null; break; fi
  if [ $next != $q ]&&cap $next; then q=$next; fi
  [ $((n%15)) = 0 ]&&echo "t=$(($(date +%s)-t0))s ${w}W ${h}C own=${o}C card=${g}W cap=${q}% log=$(stat -c %s "$LOG")B age=$(($(date +%s)-$(stat -c %Y "$LOG")))s | $(tail -n1 "$LOG"|tr -d '\r'|cut -c1-90)"
done
wait $job; rc=$?; [ $killed = 0 ]||rc=75; if [ $rc = 0 ]; then end; else docker buildx stop $NAME </dev/null; fi
echo "END exit=$rc peak=${peak}W top=${top}C after $(($(date +%s)-t0))s"; exit $rc
