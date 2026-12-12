---
kind: queue-item
order: 500
source: found while planning AZ-4619 to AZ-4621 (owner decision D36, 2026-12-12)
origin: agent
severity: medium
depends_on: [AZ-4619]
status: claimed
loop: 1
blocked_on:
created: 2026-12-12
scanned: 2026-12-12
---
# The desktop app ships its third-party notices, the Slint GPL text among them

## Problem
D36 gives the web and phone apps generated notices. The desktop daemon and the Slint settings window ship Rust crates
too, Slint under GPL-3.0-only (ADR-011 Notes ask for its text in the notices), and have no notices file or view.

## Outcome
The desktop package carries a notices file made by `scripts/licences/notices.sh desktop` for the daemon and the settings
window, and the settings window links to it.

## Code sections
`src/desktop/settings/`, `src/desktop/daemon/`, `scripts/ci/desktop-build-settings.sh`, `licences/`.

## Acceptance checks
The desktop build's notices list the Slint crates with the GPL-3.0 text; `check-notices.sh desktop` passes on it.

## Needs
none
