# Cumulative Code Review

**Batches**: 259-261 (AZ-4520 part 3: the check-in; AZ-4521 parts 1-2: the main server side, the data server's link) | **Date**: 2026-12-18 | **Verdict**: PASS

## Findings

None open. The batch reviews fixed three findings (one High: the replication sweep at start).

## Checked across the batches

- **One HTTPS client rule**: the check-in (259) and the link (261) both build through `https.rs`: platform trust, no redirect, no proxy, plain HTTP only to a loopback host. The tunnel client (255) keeps its own WebSocket connector with the same rule.
- **Both ends of the routes match**: every path of `MainLink` is the same text as 11's route constants (checked by search); the status report body is the member list 11's `report_request` accepts; the token travels as a bearer, as 11's data server layer reads it; the rotated token header name is 11's.
- **The main server serves what the link calls**: batch 260 hands `DataServerServices` to 11 on every main server, so the link's calls reach real ports with no data server setting on the main server.
- **No secret in logs**: the check-in address is never logged; the link logs no token; reqwest errors are logged without their URL.

## Left for the next batches

The data server role (settings, composition, run loop calling join, key refresh, copy, removals, repair, self-check, dated copies, standby, status report and check-in), the operator commands, the component test.
