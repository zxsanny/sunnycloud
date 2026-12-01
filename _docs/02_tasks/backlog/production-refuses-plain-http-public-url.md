---
kind: queue-item
order: 400
source: found in batch 153 (AZ-4419 worker)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-12-01
scanned:
---
# Production refuses an `http://` public URL

## Problem
The rule "an `http://` public URL is allowed only in development" lived in sc_config's `check_public_url`
(`section.rs`, removed in AZ-4419), which ran only for `load::<ApiSettings>`: `serve` and `doctor` never ran it. 01's
`IdentityConfig` rule (`config.rs` `check_public_url`) never looks at the environment, and nothing else forbids
`allow_plain_http_dev` in production, so `environment=production` with `allow_plain_http_dev=on` accepts an `http://`
public URL (cookies and redirect URIs built from it). Today the rule is enforced nowhere for `serve`.

## Outcome
`serve` refuses `allow_plain_http_dev=on` when `environment=production` (`ForbiddenInRelease`, naming the key), and
01's tests pin the three environment cases (production, test, development) through the loader `serve` uses.

## Code sections
`src/components/01_identity/src/config.rs`, `src/shared/config/src/table.rs` (`allow_plain_http_dev`),
`src/components/01_identity/tests/config_public_url.rs`, the MVP env (`deploy/mvp/mvp.env.example`: check it sets neither).

## Acceptance checks
`environment=production` with `allow_plain_http_dev=on` refuses the start naming `allow_plain_http_dev`; development
with the flag and an `http://` URL still starts.

## Needs
none

## Constraints
Check the MVP env and the test stack still start: the test stack runs `development` with the flag on.
