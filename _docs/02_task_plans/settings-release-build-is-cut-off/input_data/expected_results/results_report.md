# Expected results (loop 12)

| input | expected |
|---|---|
| `WATCHDOG_TICK=2 WATCHDOG_STALL=3 watchdog.sh -- <8 s silent busy loop>` | heartbeats `state=BUSY cpu=<n>s`, `DONE`, exit 0 |
| `WATCHDOG_TICK=2 WATCHDOG_STALL=3 watchdog.sh -- sleep 20` | `STALLED`, exit 124 after 3 s |
| `... -- bash -c '<5 s busy>; sleep 30'` | BUSY, then STALLED, exit 124 |
