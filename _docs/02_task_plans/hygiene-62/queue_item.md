---
kind: queue-item
order: 900
source: hygiene.md entry 2 (loop 40); the owner's yes in chat, 2026-12-29 ("Yes, add it")
origin: operator
severity: medium
depends_on: []
status: claimed
loop: 62
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# The local try-out stack on rig: an opt-in start without the sandbox

## Problem
AppArmor on rig refuses the sandbox of the stack's units (`226/NAMESPACE`). `scripts/dev/acceptance-up.sh` says so only after
60 s of waiting, and each loop that needs the stack there edits a scratch copy of the script by hand.

## Outcome
Without a setting the script tries one sandboxed unit first and stops with the reason. `ACC_NO_SANDBOX=1` starts api and
worker without the sandbox, on this machine only, without decoders and the Office process.

## Code sections
`scripts/dev/acceptance-lib.sh`, `scripts/dev/acceptance-up.sh`, `scripts/dev/acceptance-status.sh`.

## Acceptance checks
1. On rig a start without the setting ends within seconds, names the reason and the setting, and leaves nothing running.
2. With the setting it ends with `up at`; `acceptance-status.sh` ends with 0; every listener is on 127.0.0.1;
   `acceptance-api-ctl.sh stop` and `start` work; `acceptance-down.sh` leaves nothing.
3. The setting together with `ACC_HOST` other than `localhost` is refused, and so is any value but 0 and 1.
4. The restrictions that need no namespace stay on (`NoNewPrivs` and a system call filter in `/proc/<pid>/status`).
5. `mvp-lib.sh`, which starts the live-like stack, is unchanged.

## Constraints
The default stays the sandbox. No release build on rig: the check uses the binaries of 2026-12-25 (`ACC_SKIP_BUILD=1`).
