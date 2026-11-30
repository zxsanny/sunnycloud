---
kind: queue-item
order: 400
source: cumulative review of batches 149-151 (finding 10; AZ-4023 flagged concern 3)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-11-30
scanned:
---
# A release install's api reaches its public URL through Caddy without hairpin NAT

## Problem
`doctor`'s `public_url` check (AZ-4023) resolves and connects to the configured public URL from inside the api
container. The test stack passes because Caddy carries the alias `sunnycloud.test` on the `proxy` network
(`tests/compose.test.yml`). The release layout (`_docs/02_document/deployment/containerization.md:144,203`,
`deploy/compose/`) gives the api no such path: it depends on public DNS plus hairpin NAT on the host's router, so an
install without hairpin NAT gets a `public_url` Fail at the install check (AC-22).

## Outcome
The release compose file gives Caddy the `${PUBLIC_HOST}` alias on `proxy` (or documents `extra_hosts`), the install
guide states it, and `doctor` on a fresh release install has no `public_url` finding on a network without hairpin NAT.

## Code sections
`deploy/compose/` (the release compose file and `.env.example`), `_docs/02_document/deployment/containerization.md`,
the install guide, `deploy/tests/` (the compose checks).

## Acceptance checks
A release stack on a network without hairpin NAT: `doctor` shows `public_url` Ok.

## Needs
none

## Constraints
The alias must not let the api bypass Caddy for client traffic (the api only uses it for the doctor probe).
