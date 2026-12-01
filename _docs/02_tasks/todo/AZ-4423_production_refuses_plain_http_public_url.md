# Production refuses allow_plain_http_dev

**Task**: AZ-4423_production_refuses_plain_http_public_url
**Name**: Production refuses allow_plain_http_dev
**Description**: serve refuses allow_plain_http_dev=on in production
**Complexity**: 2 points
**Dependencies**: AZ-4419, AZ-4417
**Component**: 01 identity (config)
**Tracker**: AZ-4423
**Epic**: AZ-3623
**Ref**: backlog `production-refuses-plain-http-public-url`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `production-refuses-plain-http-public-url`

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
