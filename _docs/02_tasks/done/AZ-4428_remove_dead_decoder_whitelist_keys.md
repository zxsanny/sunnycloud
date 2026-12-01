# Remove the dead decoder whitelist config keys

**Task**: AZ-4428_remove_dead_decoder_whitelist_keys
**Name**: Remove the dead decoder whitelist config keys
**Description**: The two decoder whitelist keys are removed from the table and the docs
**Complexity**: 1 points
**Dependencies**: AZ-3849, AZ-3763
**Component**: 10 decoder (config)
**Tracker**: AZ-4428
**Epic**: AZ-3634
**Ref**: backlog `config-remove-dead-decoder-whitelist-keys`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `config-remove-dead-decoder-whitelist-keys`

## Problem
`src/shared/config/src/table.rs:268-269` declares `decoder_format_whitelist` and `decoder_codec_whitelist`, and `01_helper_config.md:48` and the 10 description (`:91`) call them configurable, but `src/decoder/src/config.rs` never reads them: an operator who sets them changes nothing, silently.

## Outcome
The two keys are removed from the table and the docs (the fixed lists of gate S5 stay), or, if the owner prefers, they may only narrow the compiled list and are refused otherwise.

## Code sections
`src/shared/config/src/table.rs`, `src/decoder/src/config.rs`, `_docs/02_document/components/01_helper_config.md` (or wherever 01's config doc lives), `_docs/02_document/components/10_decoder/description.md`.

## Acceptance checks
Setting either key either refuses the start with a clear message or has no key at all; no doc calls the lists configurable.

## Needs
none

## Constraints
The fixed lists in `src/decoder/src/ffprobe.rs` are the source of truth (decision D6, 2026-11-28).
