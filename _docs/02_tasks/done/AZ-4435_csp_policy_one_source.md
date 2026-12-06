# The web app's CSP string has one source

**Task**: AZ-4435_csp_policy_one_source
**Name**: The web app's CSP string has one source
**Description**: The web app's CSP string has one source
**Complexity**: 2 points
**Dependencies**: AZ-4021, AZ-4420
**Component**: deploy and edge checks
**Tracker**: AZ-4435
**Epic**: AZ-3621 (E-00)
**Note**: REMOVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): `deploy/tests/check-caddyfile.sh` and the `edgekit.py` copy were deleted; one assertion in `src/web/tests/e2e/web-session.spec.ts` (test "IT-16-9 header half") compares the served header with `csp.txt`.
**Ref**: backlog `csp-policy-one-source`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `csp-policy-one-source`

## Problem
The 16 §5 policy string is written in five places: `deploy/compose/Caddyfile`, `deploy/compose/Caddyfile.mvp`,
`tests/e2e/server/web-server.ts:11`, `deploy/tests/check-caddyfile.sh`, `tests/consumer/suites/edge/edgekit.py`. A change
(for example `object-src 'none'` for the v1.2 vault page) must find all five.

## Outcome
The checks read the string from one file (for example `deploy/compose/csp.txt` or the release Caddyfile itself), and the
two Caddyfiles either import a shared snippet or are checked to carry the same string.

## Code sections
the five files above.

## Acceptance checks
Changing the policy in its one source makes every check follow, or fail where a copy differs.

## Needs
none

## Constraints
The release Caddyfile stays readable on its own for operators.
