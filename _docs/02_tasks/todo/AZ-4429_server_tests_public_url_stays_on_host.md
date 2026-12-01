# Server tests keep the public URL on the host

**Task**: AZ-4429_server_tests_public_url_stays_on_host
**Name**: Server tests keep the public URL on the host
**Description**: The server tests' public URL never leaves the machine
**Complexity**: 2 points
**Dependencies**: AZ-4023
**Component**: 12 server (tests)
**Tracker**: AZ-4429
**Epic**: AZ-3647
**Ref**: backlog `server-tests-no-real-dns-for-public-url`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `server-tests-no-real-dns-for-public-url`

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
