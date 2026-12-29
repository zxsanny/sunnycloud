---
kind: queue-item
order: 900
source: found in passing
origin: agent
severity: low
depends_on: []
status: blocked
blocked_on: the new power supply of rig (entry 1), around mid-January 2027
created: 2026-12-25
scanned:
---
# Hygiene: small findings that share one loop

1. **The Android emulator sometimes does not start** (low; batch 191, 2 of about 14 starts on 2026-12-11). The log says
   `Unable to connect character device modem: address resolution failed for ::1:<port>: Name or service not known` and the phone
   has no network. Batch 192 turned IPv6 off in that container (`tests/compose.test.yml`), so `::1` cannot be picked any more.
   Check: 20 starts in a row reach a test; then remove this entry. Heavy work: after rig's move to the new power supply.
