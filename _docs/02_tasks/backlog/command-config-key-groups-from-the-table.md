---
kind: queue-item
order: 500
source: cumulative review of batches 155-157 (C5)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-02
scanned:
---
# The key-group test reads the table, not the owners' source text

## Problem
`each_key_group_lists_exactly_the_keys_its_owner_reads` (`src/server/tests/command_config.rs:101-140`) scrapes every
`settings.<key>` text in the owners' source files. Batch 156 had to name the `PROVIDERS` closure parameter `settings` to
satisfy it; naming it `s` silently shrinks the scraped set.

## Outcome
The group lists are checked against the table's reader flags (`A`/`W`/`R`, `table.rs`) or against a key list the owner exports
(for identity, the keys of `PROVIDERS` plus the plain reads), not against source text.

## Code sections
`src/server/tests/command_config.rs`, `src/shared/config/src/table.rs`, `src/components/01_identity/src/config.rs`.

## Acceptance checks
Renaming a closure parameter in `01_identity/src/config.rs` does not change the test; a key added to a provider and missing
from the group list fails it.

## Needs
none

## Constraints
none
