---
kind: queue-item
order: 500
source: found in batch 151 (review F6 of AZ-4023)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-30
scanned:
---
# The MVP host passes the doctor's public URL check

## Problem
AZ-4023 added `doctor` checks for the public URL (https, resolution, TLS 1.3, HTTP/2) and the proxy. On the MVP host
`public_url` fails the handshake while Caddy serves the Let's Encrypt staging certificate (`mvp-up.sh` default). The
`proxy` check is Ok there: `mvp.env` sets `SUNNYCLOUD_TRUSTED_PROXIES=127.0.0.1/32` (corrected by the cumulative review
of batches 149-151).

## Outcome
With the production certificate (the runbook's own switch) `mvp-cli.sh doctor` shows no `public_url` finding; the
runbook note added in batch 151 is removed then.

## Code sections
`_docs/04_deploy/mvp_runbook.md` (CLI and health report).

## Acceptance checks
`mvp-cli.sh doctor` on the MVP host with the production certificate: no `public_url` finding.

## Needs
none (the staging-to-production certificate switch is the runbook's own step)

## Constraints
none
