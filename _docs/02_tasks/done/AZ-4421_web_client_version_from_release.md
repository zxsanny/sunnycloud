# Web app: the client header carries the release version

**Task**: AZ-4421_web_client_version_from_release
**Name**: Web client version from the release
**Description**: The web build takes its client version from the release's version source and fails when it differs from the api image's version
**Complexity**: 2 points
**Dependencies**: AZ-3935 (SPA scaffold), AZ-3804 (version gate)
**Component**: 16 web_app (+ the api image's web stage)
**Tracker**: AZ-4421
**Epic**: AZ-3632 (E-26)
**Ref**: backlog `web-client-version-from-release`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `web-client-version-from-release`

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

## Status (batch 153, 2026-12-01)

Built: `src/web/scripts/version.mjs` (`resolveWebVersion`), used by `src/web/vite.config.ts` for the `__APP_VERSION__` define. The api image's version is the `VERSION` build argument of `deploy/docker/api.Dockerfile` (no release workflow exists yet; `scripts/ci/build-images.sh` passes `VERSION`, default `0.0.0-ci`). The web stage now takes `ARG VERSION` and `ARG WEB_VERSION` and runs `bun run build` with `IMAGE_VERSION=$VERSION`. A release `VERSION` (MAJOR.MINOR.PATCH, the only form the server's gate parses) becomes the bundle's `web/<version>`; a differing `WEB_VERSION` fails the build; a non-release `VERSION` (`0.0.0-ci`, `0.0.0-dev`, `dev`) keeps `package.json`'s version, because the gate refuses a pre-release header. Tests: `src/web/tests/version.test.ts` (15). Not run here: the `docker build` itself (no docker).
