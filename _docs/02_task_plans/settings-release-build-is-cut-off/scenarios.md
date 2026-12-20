# Scenarios: CI watchdog counts processor time (loop 12)

| # | actor / trigger / state | proposed behaviour | status | AC |
|---|---|---|---|---|
| 1 | a long silent link that computes | not ended; heartbeat says BUSY | confirmed | WD-1, WD-3 |
| 2 | a step waiting on nothing (deadlock, stdin) | STALLED after the limit, exit 124 | confirmed | WD-2 |
| 3 | a step that worked, then hangs | STALLED once its processes stop using processor time | confirmed | WD-2 |
