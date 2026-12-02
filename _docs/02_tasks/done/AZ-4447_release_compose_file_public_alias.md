# The release compose file exists only as an outline

**Task**: AZ-4447_release_compose_file_public_alias
**Name**: The release compose file exists only as an outline
**Description**: The release compose file exists only as an outline
**Complexity**: 3 points
**Dependencies**: AZ-4420
**Component**: deploy (release)
**Tracker**: AZ-4447
**Epic**: AZ-3621
**Note**: WAIVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): the compose check `deploy/tests/check-release-compose.sh` was deleted; the file is verified by use on the rig.
**Ref**: backlog `release-compose-file-public-alias`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `release-compose-file-public-alias`

## Problem
`deploy/compose/` holds only `compose.dev.yml` and `compose.mvp.yml`. The release compose file
(`deploy/compose.yml`) exists only as the outline in `_docs/02_document/deployment/containerization.md`;
`deploy/tests/check-caddyfile.sh` already says so. AZ-4420 documented the `${PUBLIC_HOST}` alias for Caddy on the
`proxy` network (so the api reaches its public URL without hairpin NAT) in that outline, but there is no real service to
carry it, so "`doctor` shows `public_url` Ok on a release stack without hairpin NAT" cannot be run.

## Outcome
The release compose file exists as the outline describes (fixed `proxy` 172.29.1.0/24 and `backend` 172.29.0.0/24,
Caddy at 172.29.1.2 with `networks: proxy: { aliases: ["${PUBLIC_HOST}"] }`, the api with no `extra_hosts` bypass),
with a static check that the alias is present and a stack run of `doctor`'s `public_url` finding.

## Code sections
`deploy/compose.yml` (new), `deploy/tests/` (compose check), `_docs/02_document/deployment/containerization.md`.

## Acceptance checks
`docker compose -f deploy/compose.yml config` parses; the check finds the alias on Caddy and no `extra_hosts` on the api;
on a stack without hairpin NAT `doctor` shows `public_url` Ok.

## Needs
none

## Constraints
Part of the release layout the owner has not asked to ship yet: ask before building more than the file and its checks.

## Operator OK (2026-12-02)
The operator answered "yes ok on all": the file and its static checks are built. The stack run of `doctor`'s `public_url` finding needs a release stack and stays a later step unless a test stack can carry it.

