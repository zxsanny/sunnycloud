---
kind: queue-item
order: 500
source: found in the cumulative review of batches 140-142 (findings 8, 11, 12)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-28
scanned:
---
# Decoder: one on/off config type, the NVENC probe's params version, a log line for an early wall refusal

## Problem
- The `nvenc` on/off check is written twice (`src/decoder/src/config.rs:15-16`, `:115-117`; `src/worker/src/settings.rs:10-11`, `:22`) while `sc_config` types the key as `Text` (`src/shared/config/src/table.rs:256`); module-layout rule 3: cross-cutting config is never re-implemented.
- The start-up NVENC probe proves the flags of `CURRENT_PARAMS_VERSION` (`src/decoder/src/nvenc.rs:24`, `:175`), not the `params_version` a job names; 10's layout entry says "never `policy`" (`module-layout.md:105`, ADR-010). No effect while only version 1 exists.
- Since batch 142 a request whose wall is spent before its next child answers `LimitExceeded{wall}` without the "media tool failed" log line (`src/decoder/src/exec.rs` `child_limits`).

## Outcome
An on/off choice type in `sc_config` used by both; the probe covers every table version with NVENC values, or 10's
layout entry records the exception; one log line for the early refusal.

## Code sections
`src/shared/config/`, `src/decoder/src/config.rs`, `src/decoder/src/nvenc.rs`, `src/decoder/src/exec.rs`, `src/worker/src/settings.rs`, `_docs/02_document/module-layout.md`.

## Acceptance checks
Both crates read `nvenc` through the shared type (an unknown value is refused at start with one message); the early wall refusal is logged once.

## Needs
none

## Constraints
NVENC stays off by default (ADR-016).
