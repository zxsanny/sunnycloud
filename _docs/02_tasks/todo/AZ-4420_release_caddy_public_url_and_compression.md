# Release Caddy: public URL alias and a compressed web bundle

**Task**: AZ-4420_release_caddy_public_url_and_compression
**Name**: Release Caddy: public URL path and compression
**Description**: Caddy carries the public host alias on the proxy network so the api reaches its public URL without hairpin NAT, and the release Caddyfile compresses the web app's files (never /api)
**Complexity**: 3 points
**Dependencies**: AZ-4021 (release Caddyfile), AZ-4023 (doctor public_url check)
**Component**: Bootstrap (deployment, `deploy/compose/`)
**Tracker**: AZ-4420
**Epic**: AZ-3621 (E-00)
**Ref**: backlog `release-public-url-resolves-to-caddy`, `web-bundle-compression`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `release-public-url-resolves-to-caddy`

## Problem
`doctor`'s `public_url` check (AZ-4023) resolves and connects to the configured public URL from inside the api
container. The test stack passes because Caddy carries the alias `sunnycloud.test` on the `proxy` network
(`tests/compose.test.yml`). The release layout (`_docs/02_document/deployment/containerization.md:144,203`,
`deploy/compose/`) gives the api no such path: it depends on public DNS plus hairpin NAT on the host's router, so an
install without hairpin NAT gets a `public_url` Fail at the install check (AC-22).

## Outcome
The release compose file gives Caddy the `${PUBLIC_HOST}` alias on `proxy` (or documents `extra_hosts`), the install
guide states it, and `doctor` on a fresh release install has no `public_url` finding on a network without hairpin NAT.

## Code sections
`deploy/compose/` (the release compose file and `.env.example`), `_docs/02_document/deployment/containerization.md`,
the install guide, `deploy/tests/` (the compose checks).

## Acceptance checks
A release stack on a network without hairpin NAT: `doctor` shows `public_url` Ok.

## Needs
none

## Constraints
The alias must not let the api bypass Caddy for client traffic (the api only uses it for the doctor probe).

## From backlog `web-bundle-compression`

## Problem
Neither the release Caddyfile (`deploy/compose/Caddyfile:66-74`, no `encode`) nor the API (`11_http_api/src/spa.rs`, no
compression layer) compresses the web app's files, and batch 147 turned `wasm-opt` off (+33 % on the `.wasm`). About
0.5 MB per first load; hashed assets are then cached for a year.

## Outcome
`encode zstd gzip` in the web-app `handle` of the release Caddyfile only (never on `/api`, so no compression oracle on
API answers), pinned by `deploy/tests/check-caddyfile.sh`; optionally binaryen pinned so `wasm-opt` can return.

## Code sections
`deploy/compose/Caddyfile`, `deploy/tests/check-caddyfile.sh`, `src/sync-core-wasm/Cargo.toml`, `scripts/ci/install-tools.sh`.

## Acceptance checks
A built asset fetched with `Accept-Encoding: gzip` comes back gzip; an `/api` answer never does.

## Needs
none

## Constraints
none
