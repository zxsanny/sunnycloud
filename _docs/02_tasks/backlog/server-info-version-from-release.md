---
kind: queue-item
order: 400
source: found in batch 153 (AZ-4421 worker)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-12-01
scanned:
---
# `server-info` reports the image's release version, not the Rust package version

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
