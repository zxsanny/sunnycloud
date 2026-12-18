# Batch Report

**Batch**: 259
**Tasks**: AZ-4520_copy_status_and_alarms (part 3 of 3: the check-in call)
**Date**: 2026-12-18
**Tracker**: stays In Progress. The code of AZ-4520 is complete; what remains is wiring, owned by AZ-4521: the data server's report call on the HTTP link, `DataServerHealth` in `HealthContributors`, the minute timer calling `CheckIn::send` on both machines, and the status command (13)
**Last cumulative review**: batches 256-258

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Check-in | `status/sender.rs` (`CheckIn`, `CheckInSetupError`), `Cargo.toml` (reqwest with `rustls-no-provider`, as 01) | D14: all well to the address, a failure to `<address>/fail` with codes and counts; nothing without an address; the last success kept; one warning per outage; the address (the check's secret) never logged |

**Assumption, safe to accept unread**: the dead man's switch convention (`<address>` and `<address>/fail`, `POST` with a text body) is the one hosted and self-hosted check-in services share; D14 names no service. A different service is a change of this one file.

## Task Results

| AC | Test (`status/sender_tests.rs`, a loopback service) |
|----|------|
| AC-8 | all well and a failure reach their own paths with codes and counts as the body |
| AC-9 | `CheckInMessage::from_status(None)` is `status_unknown 1` (batch 257) |
| AC-10 | no address and a blank one send nothing |
| AC-11 | refused and unreachable calls fail, the last success stays, the next call is made |
| setup | plain HTTP to another host and other schemes refused |

## Checks

`rust-lint.sh` OK; `cargo test -p sunnycloud-data-server` all pass; `check-db-gates.sh` 6/6; `check-pinning.sh` 0 unpinned (one new lock edge, no new package).
