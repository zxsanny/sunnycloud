---
kind: queue-item
order: 500
source: found in batch 151 (AZ-4023 worker)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-30
scanned:
---
# Server tests make no real network call for the doctor's public URL

## Problem
`src/server/tests/support/mod.rs:245` sets `SUNNYCLOUD_PUBLIC_URL=https://cloud.example.org`. Since AZ-4023 the
`doctor` command's `public_url` and `proxy` checks resolve and connect to that host, so `doctor_findings`,
`doctor_command` and similar tests reach the real internet (example.org) and depend on it answering within the probe
timeout. Several assertions use the same URL (`doctor_findings.rs:145`, `doctor_preflight.rs:61`, the Host of
`serve_support/http.rs`), so changing it touches them all.

## Outcome
The support's public URL points at a name that never leaves the host (for example a `.invalid` name or a local refused
port) and the dependent assertions follow it; the doctor findings of those tests are asserted explicitly.

## Code sections
`src/server/tests/support/mod.rs`, `doctor_findings.rs`, `doctor_preflight.rs`, `serve_support/`.

## Acceptance checks
The server test suite passes with the network disabled.

## Needs
none

## Constraints
none
