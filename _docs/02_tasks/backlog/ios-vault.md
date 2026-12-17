---
kind: queue-item
order: 530
source: AZ-4025, AZ-4026, AZ-4027 (flagged concern: no task for the iPhone), batches 238 to 240
origin: agent
severity: high
depends_on: [AZ-4027]
status: ready
blocked_on:
created: 2026-12-17
scanned:
---
# The vault on the iPhone

## Problem
Epic E-28 has no task for the vault. The Rust library (`mobile_vault`) has no Android code and the screens are the shared
Flutter ones, so what is missing is the Swift side.

## Outcome
The iPhone app of v1.2 has the Vault tab with the same screens as Android.

## Code sections
`scripts/ci/ios-*.sh` and `mobile-check-bindings.sh` (the library from `mobile_vault` and its Swift), `src/mobile/ios/` (the
vault channel as in `contracts/17_android_app/vault_channel.md`, the Files picker and "Save to Files", lock after 5 minutes
away, no picture of the recovery key), `src/mobile/lib/` only if a screen needs an iOS part.

## Acceptance checks
The vectors of the vault core pass through Swift (they have never run, `NOT-RUN(H-MAC)`). A vault made on Android opens on an
iPhone and the other way round. The app of v1.0 and v1.1 has no vault.

## Needs
The owner's Mac with Xcode.
