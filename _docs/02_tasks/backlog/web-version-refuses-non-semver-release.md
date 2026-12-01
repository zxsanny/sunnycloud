---
kind: queue-item
order: 500
source: cumulative review of batches 152-154 (C7)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-01
scanned:
---
# A release-looking VERSION that is not strict semver fails the web build

## Problem
src/web/scripts/version.mjs:36-48: a VERSION such as `v1.2.3` or `1.2` silently keeps package.json's 0.x for the web client, while the server reports the raw value. With a `min_client_version` above 0.x the web app would get a 426 with no build failure. `ARG VERSION=0.0.0-dev` is declared three times in deploy/docker/api.Dockerfile.

## Outcome
A VERSION that starts with `v` or has one or two dots fails the web build naming the value; the non-release forms (0.0.0-ci, dev) still pass.

## Code sections
src/web/scripts/version.mjs, src/web/tests/version.test.ts, deploy/docker/api.Dockerfile

## Acceptance checks
`VERSION=v1.2.3` fails the build; `0.0.0-ci`, `dev` and `1.2.3` pass.

## Needs
none

## Constraints
none
