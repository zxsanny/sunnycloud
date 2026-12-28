---
kind: queue-item
order: 900
source: found in passing
origin: agent
severity: low
depends_on: []
status: blocked
blocked_on: owner (entry 1 waits for the new power supply, entry 2 for a yes to a start without the sandbox); entry 3 for D90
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
3. **Eight Dependabot pull requests wait, the oldest since November** (medium; found 2026-12-28, three small ones went into loop 53).
   Each needs more than a new version number: Postgres (PR 21 proposed a newer 18 image on 2026-12-28 and version 19, a major
   step for the live database, on 2026-12-29; it changes 1 of the 15 places that name the image), Rust 1.100.1 (PR 19 changes the images only, not
   the pinned toolchain), Bun 1.5.0 (PR 20, two test jobs fail), `rusqlite` 0.43 (PR 9, the desktop index), `maxminddb` 0.33
   (PR 5), `tokio-tungstenite` 0.30 (PR 10, three jobs fail), `actions/setup-java` 6 (PR 7, four jobs fail),
   `zbus` 5.19.1 (PR 16, published 2026-12-28: take it once it is a week old).
   Before taking any of them, look at the publishing date of every package the lock file changes: Dependabot waits three days for
   the package it proposes, but `syn` came along with `clap` on the day it was published (loop 53).
   Check: each is taken in every place that names it with CI green, or its refusal is written here with the reason.
