# server-info reports the image's release version

**Task**: AZ-4422_server_info_version_from_release
**Name**: server-info reports the image's release version
**Description**: The api image's VERSION build argument reaches the binary and server-info reports it
**Complexity**: 2 points
**Dependencies**: AZ-3804, AZ-4421
**Component**: 11 http_api (+ the api image)
**Tracker**: AZ-4422
**Epic**: AZ-3644
**Ref**: backlog `server-info-version-from-release`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `server-info-version-from-release`

## Problem
`GET /api/v1/server-info` `version` is `env!("CARGO_PKG_VERSION")` (`src/server/src/dispatch.rs:127`,
`src/server/src/root/base.rs:62`), `0.1.0` for every build. `_docs/02_document/deployment/containerization.md`
(AC-64 row) says the version labels and server-info come from the `VERSION` and `REVISION` build arguments, and
`deployment_procedures.md` step 5 ("server-info shows the new version") will not hold for a release. The web app's
client header now follows the image's `VERSION` (AZ-4421); the server's own reported version is a second source that
drifts.

## Outcome
The api image's `VERSION` build argument reaches the binary (an environment variable set in the image, or a build-time
define read at compile time) and `server-info` reports it; a non-release value (`0.0.0-ci`, `dev`) is reported as is.
One source for the OCI label, `server-info` and the web client header.

## Code sections
`deploy/docker/api.Dockerfile` (builder and runtime stages), `src/server/src/dispatch.rs`, `src/server/src/root/base.rs`,
`_docs/02_document/contracts/11_http_api/server_info.md`, `containerization.md` (Build args: also mention `WEB_VERSION`).

## Acceptance checks
An api image built with `--build-arg VERSION=1.2.3` answers `server-info.version` `1.2.3`; the CI image
(`0.0.0-ci`) answers `0.0.0-ci`.

## Needs
none

## Constraints
The version gate parses only `MAJOR.MINOR.PATCH` from clients; the server's own version is not parsed by it.
