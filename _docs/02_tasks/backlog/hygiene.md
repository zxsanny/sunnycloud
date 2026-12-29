---
kind: queue-item
order: 900
source: found in passing
origin: agent
severity: low
depends_on: []
status: blocked
blocked_on: owner (entry 1 waits for the new power supply, entry 2 for a yes to a start without the sandbox; entry 3 is free and joins the next loop on the decoder)
created: 2026-12-25
scanned:
---
# Hygiene: small findings that share one loop

1. **The Android emulator sometimes does not start** (low; batch 191, 2 of about 14 starts on 2026-12-11). The log says
   `Unable to connect character device modem: address resolution failed for ::1:<port>: Name or service not known` and the phone
   has no network. Batch 192 turned IPv6 off in that container (`tests/compose.test.yml`), so `::1` cannot be picked any more.
   Check: 20 starts in a row reach a test; then remove this entry. Heavy work: after rig's move to the new power supply.
2. **The acceptance stack does not start on rig, and says so only after 60 s** (medium; loop 40). AppArmor refuses the units'
   sandbox (`226/NAMESPACE`). `scripts/dev/acceptance-up.sh` should try one sandboxed unit first and stop with the reason, and
   offer the way the owner allowed on 2026-12-25 (N29) as an explicit setting: api and worker without the sandbox, on
   127.0.0.1 only, no decoders. Loop 43 did not do it: the session's permission check refused the change.
3. **Photo tests of the decoder run out of time beside other jobs** (low; loops 56 and 57). `image_fidelity::` tests fail with
   "expected a job response, got Silence" (`src/decoder/tests/common/mod.rs:389`) while other projects keep rig busy, and pass on a
   calm rig. The test's own time limit per photo is too short for a loaded host. Check: ten runs beside a full load pass.
