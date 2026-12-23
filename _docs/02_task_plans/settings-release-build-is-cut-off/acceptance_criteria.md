# Acceptance criteria: CI watchdog counts processor time (loop 12)

| id | criterion | target |
|----|-----------|--------|
| WD-1 | A silent command that keeps using processor time is not ended | limit 3 s, silent 8 s busy command: exit 0 |
| WD-2 | A silent command that uses no processor time is ended as STALLED | limit 3 s, `sleep 20`: exit 124 within 5 s |
| WD-3 | The heartbeat shows the processor time | `cpu=<n>s` on every heartbeat line |
| WD-4 | The nightly `settings-release` job passes | 5 nights in a row (checked after the loop: leftover) |
