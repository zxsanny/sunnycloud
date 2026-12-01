---
kind: queue-item
order: 500
source: cumulative review of batches 152-154 (C1)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-01
scanned:
---
# Each identity provider's key list is written once

## Problem
`IdentityConfig::from_settings` (src/components/01_identity/src/config.rs:60-135) writes the keys of each provider twice: the `unset_keys_of_partial` lists and the `if let (Some..)` blocks that build the providers. A key added in one place only makes a provider build without being refused, or be refused while built.

## Outcome
One `(provider, [keys])` table drives both the partly-configured refusal and the provider build.

## Code sections
src/components/01_identity/src/config.rs

## Acceptance checks
Adding a key to a provider in the table changes both the refusal and the build; the existing config tests stay green.

## Needs
none

## Constraints
none
