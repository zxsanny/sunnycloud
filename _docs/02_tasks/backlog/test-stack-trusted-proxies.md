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
Batch 151 (AZ-4023) gave the test stack's `proxy` network a fixed subnet (172.29.11.0/24), Caddy a fixed address
(172.29.11.2) and the api `SUNNYCLOUD_TRUSTED_PROXIES=172.29.11.2/32`, as a release install does. What remains: no
suite proves that two clients behind Caddy are now recorded with two addresses (AZ-4021's forged-header case still
proves a client cannot plant one).

## Outcome
A case shows two consumers get two addresses (per-address rate limits and recorded IPs such as `requester_ip`).
