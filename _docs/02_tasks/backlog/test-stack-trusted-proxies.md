---
kind: queue-item
order: 500
source: found in batch 146 (AZ-4021 worker)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# The test stack trusts Caddy as a proxy, as a release install does

## Problem
`tests/compose.test.yml:51` (`x-sunnycloud-env`) sets no `SUNNYCLOUD_TRUSTED_PROXIES`, and the `proxy` network has no
fixed subnet, while the release layout gives Caddy a fixed address (`containerization.md`, `caddy` 172.29.1.2). So in the
test stack the API counts Caddy's address for every client: per-address rate limits and recorded IPs (`requester_ip`,
`approver_ip`) see one client, unlike production. AZ-4021's forged-header case still proves a client cannot plant an
address.

## Outcome
The test stack's proxy network and Caddy address match the release layout and the API trusts that address, so suites see
client addresses as production does; a case shows two consumers get two addresses.

## Code sections
`tests/compose.test.yml`, `tests/consumer/suites/edge/`, `_docs/02_document/tests/environment.md`.

## Acceptance checks
A rate limit keyed by address counts two consumer addresses separately; a forged `X-Forwarded-For` is still ignored.

## Needs
none

## Constraints
none
