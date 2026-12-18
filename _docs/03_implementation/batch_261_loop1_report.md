# Batch Report

**Batch**: 261
**Tasks**: AZ-4521_pipeline_second_data_server (part 2: the data server's link to the main server)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 256-258 (the review of 259-261 follows this batch)

## Why this batch

Wiring the data server role showed that nothing implemented its end of the data server routes: the copy engine's `CopyLink` had only a test fake, and the join, the key bundle, the confirmation and the status report had no caller. `MainLink` is that end.

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Link | `21/src/main_link/{mod,call,wire}.rs` | join, key bundle, confirmation, status report, `CopyLink`, `MainClockSkew`, last contact |
| Tokens | `main_link/call.rs` | current token first, the previous once on 401/403 (never for a streamed piece); rotated token kept, previous dropped after the new one is accepted |
| HTTPS | `21/src/https.rs`, `status/sender.rs` | one client builder and address rule for the link and the check-in |

## Task Results

| What | Test (`tests/enrolment/main_link.rs`, real credentials folder, loopback main) |
|------|------|
| Rotation (AZ-4511 AC-4 on the data server side) | rotated kept, new refused then old retried, new accepted and old dropped |
| Stream body | a refused piece is sent once with the current token, to the right path |
| Clock | skew from the main server's `Date`, last contact set |

The full exchange against the real routes is the component test of AC-4 to AC-8 (a later batch).

## Checks

clippy clean; `cargo test -p sunnycloud-data-server` all pass.
