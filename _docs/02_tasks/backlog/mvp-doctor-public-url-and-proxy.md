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
# The MVP host passes the doctor's public URL and proxy checks

## Problem
AZ-4023 added `doctor` checks for the public URL (https, resolution, TLS 1.3, HTTP/2) and the proxy (trusted-proxy list,
a 3 MiB probe). On the MVP host (`scripts/dev/mvp-*.sh`, `_docs/04_deploy/mvp_runbook.md`) `proxy` warns, because no
`SUNNYCLOUD_TRUSTED_PROXIES` is set (Caddy runs on the host: every client is 127.0.0.1 to the api), and `public_url`
fails while Caddy serves the Let's Encrypt staging certificate. The MVP scripts are under active hardening work
(security audit commits of 2026-11-30), so this batch left them alone.

## Outcome
The MVP env sets `SUNNYCLOUD_TRUSTED_PROXIES=127.0.0.1/32` (the api then records real client addresses from Caddy's
header); with the production certificate `mvp-cli.sh doctor` shows no new finding; the runbook note added in batch 151
is removed.

## Code sections
`scripts/dev/mvp-lib.sh` (the api env), `_docs/04_deploy/mvp_runbook.md` (CLI and health report).

## Acceptance checks
`mvp-cli.sh doctor` on the MVP host: no `proxy` warning; with the production certificate no `public_url` finding.

## Needs
none (the staging-to-production certificate switch is the runbook's own step)

## Constraints
Coordinate with the security-hardening work on `mvp-lib.sh`.
