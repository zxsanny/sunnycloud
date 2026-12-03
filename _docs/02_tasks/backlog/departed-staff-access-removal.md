---
kind: queue-item
order: 840
source: operator, 2026-12-03 (chat): company features, to be designed in a later autodev session, after team spaces
origin: operator
depends_on: [AZ-4492, AZ-4495, AZ-4500]
status: ready
blocked_on:
created: 2026-12-03
scanned:
---
# A person who leaves the company loses access automatically

## Problem
After sign-in the server does not ask the identity provider again; it runs its own sessions and desktop device tokens.
Someone who left keeps access until an admin remembers to disable or delete their account.

Open points for the design, none decided: how the server learns that a person left, for each supported provider; how
fast access must end; what happens to the account and its files; how this fits the rule that existing sessions keep
working without internet access (`restrictions.md`, Authentication).

Rough size, not designed: 20 to 40 points.

## Outcome
A person removed at the company's identity provider loses access to the server without anyone acting on the server.

## Code sections
Components 01 identity, 07 admin, 11 http_api, 12 operator_cli, 16 web_app; ADR-008; `data_model.md` § 4.

## Acceptance checks
A person removed at the identity provider loses web, mobile and desktop access. The time limit and the rest are written
by the design.

## Needs
a test identity provider able to remove a user (which one is part of the design)

## Constraints
- A revoked session or device stops within 5 s (AC-21). The last active admin can never be removed.
- Nothing of a person's data is deleted without an explicit decision; space content stays (ADR-018).
- Authentication is a sensitive topic: the design gets its independent second opinion.
