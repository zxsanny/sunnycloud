# Each identity provider's key list is written once

**Task**: AZ-4432_identity_provider_keys_one_table
**Name**: Each identity provider's key list is written once
**Description**: Each identity provider's key list is written once
**Complexity**: 1 points
**Dependencies**: AZ-4417, AZ-4419
**Component**: 01 identity
**Tracker**: AZ-4432
**Epic**: AZ-3623
**Ref**: backlog `identity-provider-keys-one-table`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `identity-provider-keys-one-table`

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
