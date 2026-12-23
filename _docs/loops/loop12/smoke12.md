# Loop 12 smoke — the CI watchdog counts processor time (AZ-4730)

No UI: one script, run from the repository root at the close commit.

```bash
bash <<'SMOKE'
set -uo pipefail
pass=0
run() { # title, expected exit, command...
  local title="$1" want="$2"; shift 2
  local t0=$SECONDS out rc
  out="$(WATCHDOG_TICK=2 WATCHDOG_STALL=3 timeout 60 scripts/ci/watchdog.sh --name smoke -- "$@" </dev/null 2>&1)"; rc=$?
  if [ "$rc" -eq "$want" ] && grep -q 'cpu=[0-9]*s' <<<"$out"; then pass=$((pass+1)); echo "PASS ($((SECONDS-t0))s) $title: exit $rc"
  else echo "FAIL $title: exit $rc, want $want"; tail -5 <<<"$out"; fi
}
echo "[1/3] silent but busy for 8 s"; run "busy" 0 python3 -c 'import time
t=time.time()
while time.time()-t<8: pass'
echo "[2/3] silent and idle"; run "idle" 124 sleep 20
echo "[3/3] busy, then hung"; run "busy then hung" 124 bash -c 'python3 -c "import time
t=time.time()
while time.time()-t<5: pass"; sleep 30'
echo "$pass/3 steps passed"
SMOKE
```

## Agent walk
Run 2026-12-20 on zxstation: busy PASS (9 s, exit 0); idle PASS (3 s, exit 124); busy then hung PASS (8 s, exit 124). 3/3.

## For the operator
Nothing. The five green nightly runs of `settings-release` (WD-4) are checked by the agent at later loop starts:
`_docs/_process_leftovers/2026-12-20_settings-release-five-nights.md`.
