# Decoder: nvenc read through the config table, probe without policy, early wall refusal logged

**Task**: AZ-4565_decoder_config_and_policy_hygiene
**Name**: Decoder: nvenc read through the config table, probe without policy, early wall refusal logged
**Description**: Decoder: nvenc read through the config table, probe without policy, early wall refusal logged
**Complexity**: 3 points
**Dependencies**: AZ-3862
**Component**: 10 decoder (+ 09 worker settings, 01 config table)
**Tracker**: AZ-4565
**Epic**: AZ-3634
**Ref**: backlog `decoder-config-and-policy-hygiene`

The Problem, Outcome and Code sections below are the backlog item's own; the acceptance checks are this task's ACs.

## Acceptance checks (this task's ACs)
- AC-1: `nvenc` is refused at load by the shared config table for any value but `on`/`off` (one message, the table's own); the decoder and the worker no longer re-implement that check.
- AC-2: the start-up NVENC probe no longer reads the policy's current version (`media_shared::policy::CURRENT_PARAMS_VERSION`); it runs the flags of every version of the decoder's own params table, and the encoder is proven only when each passes.
- AC-3: a request whose wall is spent before its next child starts answers `LimitExceeded{wall}` and logs one line for it.

## From backlog `decoder-config-and-policy-hygiene`


## Problem
- The `nvenc` on/off check is written twice (`src/decoder/src/config.rs:15-16`, `:115-117`; `src/worker/src/settings.rs:10-11`, `:22`) while `sc_config` types the key as `Text` (`src/shared/config/src/table.rs:256`); module-layout rule 3: cross-cutting config is never re-implemented.
- The start-up NVENC probe proves the flags of `CURRENT_PARAMS_VERSION` (`src/decoder/src/nvenc.rs:24`, `:175`), not the `params_version` a job names; 10's layout entry says "never `policy`" (`module-layout.md:105`, ADR-010). No effect while only version 1 exists.
- Since batch 142 a request whose wall is spent before its next child answers `LimitExceeded{wall}` without the "media tool failed" log line (`src/decoder/src/exec.rs` `child_limits`).

## Outcome
An on/off choice type in `sc_config` used by both; the probe covers every table version with NVENC values, or 10's
layout entry records the exception; one log line for the early refusal.

## Code sections
`src/shared/config/`, `src/decoder/src/config.rs`, `src/decoder/src/nvenc.rs`, `src/decoder/src/exec.rs`, `src/worker/src/settings.rs`, `_docs/02_document/module-layout.md`.

## Backlog acceptance checks (superseded by the ACs above)
Both crates read `nvenc` through the shared type (an unknown value is refused at start with one message); the early wall refusal is logged once.

## Needs
none

## Constraints
NVENC stays off by default (ADR-016).
