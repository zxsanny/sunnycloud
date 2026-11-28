---
kind: queue-item
order: 500
source: found in batch 141 (AZ-3849 S5-D1 second opinion)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-28
scanned:
---
# Remove (or make narrow-only) the unread decoder whitelist settings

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
