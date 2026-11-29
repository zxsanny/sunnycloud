---
kind: queue-item
order: 500
source: found in batch 147 (AZ-3935 worker)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# The web app reports the release version in `X-Sunnycloud-Client`

## Problem
The web app sends `X-Sunnycloud-Client: web/0.1.0`, taken from `src/web/package.json` through a `vite.config.ts` define,
not from the image's release version. The server's minimum-version gate (AZ-3804, AC-64, FT-P-79 step 3; AZ-3935 AC-4)
compares that value, so a release whose `package.json` was not bumped looks like an old client (or the reverse).

## Outcome
The web build takes its version from the same source as the api image's version (the build argument or `VERSION` file
the release uses); a check fails the build when they differ.

## Code sections
`src/web/vite.config.ts`, `src/web/package.json`, `deploy/docker/api.Dockerfile` (web stage), the release workflow.

## Acceptance checks
An api image built for version X serves a bundle that sends `web/X`.

## Needs
none

## Constraints
none
