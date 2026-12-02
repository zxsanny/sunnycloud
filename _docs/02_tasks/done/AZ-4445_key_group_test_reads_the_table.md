# The key-group test reads the table, not the owners' source text

**Task**: AZ-4445_key_group_test_reads_the_table
**Name**: The key-group test reads the table, not the owners' source text
**Description**: The key-group test reads the table, not the owners' source text
**Complexity**: 2 points
**Dependencies**: AZ-4432
**Component**: server tests
**Tracker**: AZ-4445
**Epic**: AZ-3647
**Ref**: backlog `command-config-key-groups-from-the-table`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `command-config-key-groups-from-the-table`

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

## Status (batch 158, 2026-12-02): stopped, decision needed
The worker found that the key table cannot say which keys an owner reads: the reader flags `A/W/R/C` name binaries, not owner
components, and `KeySpec` has no owner field; the "Database (07)", "Blobstore (04)" and "Identity (01)" headings in `table.rs`
are comments. An owner export would be a hand-written list checked against another hand-written list (only the 9 identity
provider keys are real data via `PROVIDERS`; the other 18 identity keys are plain `settings.<key>` reads). Nothing was changed.
Options: (1) an owner tag on every `KeySpec` row (about 100 rows, `table.rs`, `spec.rs`, docs; the only option that makes the
table the single source), (2) identity only: export `PROVIDERS` keys plus a `PLAIN_KEYS` list and compare, (3) keep the scrape
and the `settings` parameter name. Recommended by the worker: (1). It is a design decision with a wider file list: ask the owner.

## Decision (2026-12-02, owner)
Option 3: leave the key-group test as it is (it keeps scanning `settings.<key>` in the owners' sources; the identity `PROVIDERS` closure
parameter keeps the name `settings`). No work. Closed without implementation; the fragility is accepted in writing.
