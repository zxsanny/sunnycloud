---
kind: queue-item
order: 850
source: operator, 2026-12-03 (chat): company features, to be designed in a later autodev session, after team spaces
origin: operator
depends_on: [AZ-4492, AZ-4495, AZ-4500]
status: ready
blocked_on:
created: 2026-12-03
scanned:
---
# Fuller admin panel with an activity log

## Problem
A company's administrator has a small web admin page and no view of what happened. The audit log records security
events with ids only, and no endpoint shows it to users.

Open points for the design, none decided: which functions the panel needs; which events the log shows (security events
only, or also file changes); who may read it; how long it is kept; whether it can be exported.

Rough size, not designed: 30 to 60 points.

## Outcome
An administrator manages the installation from the web and can see who did what.

## Code sections
Components 07 admin, 11 http_api, 16 web_app (admin page); helper audit log (`data_model.md` § 10.1). Space
administration is already tasked (AZ-4495).

## Acceptance checks
An admin reads an activity log in the web panel; a non-admin cannot. The rest is written by the design.

## Needs
none

## Constraints
- The audit log stays append-only for the server's database role and holds ids and codes only, no names, emails or paths.
