# Release Caddy: public URL alias and a compressed web bundle

**Task**: AZ-4420_release_caddy_public_url_and_compression
**Name**: Release Caddy: public URL path and compression
**Description**: Caddy carries the public host alias on the proxy network so the api reaches its public URL without hairpin NAT, and the release Caddyfile compresses the web app's files (never /api)
**Complexity**: 3 points
**Dependencies**: AZ-4021 (release Caddyfile), AZ-4023 (doctor public_url check)
**Component**: Bootstrap (deployment, `deploy/compose/`)
**Tracker**: AZ-4420
**Epic**: AZ-3621 (E-00)
**Note**: WAIVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): its acceptance checks `deploy/tests/check-caddyfile.sh` and the edge suite compression and public-URL cases were deleted (Caddyfile directives, not product logic).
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

## Status (batch 153, 2026-12-01)

Built, not yet run on the stack (parent runs it after the join).

- Release compose file: none exists yet (`deploy/compose.yml` is the outline in `containerization.md`; `deploy/compose/` holds only the dev and MVP files). The `${PUBLIC_HOST}` alias on `proxy` is written into that outline and the network table; the compose service itself lands with the release compose file. The test stack already carries the alias (`sunnycloud.test`).
- Install guide source (`deployment_procedures.md`): first-run step 9, the reverse-proxy variants (an `extra_hosts` entry for an operator's own proxy) and the operator checklist state the alias and that the host of `SUNNYCLOUD_PUBLIC_URL` must equal `PUBLIC_HOST`.
- `deploy/compose/Caddyfile`: `encode zstd gzip` in the web-app `handle` only.
- `deploy/tests/check-caddyfile.sh`: one `encode` handler (zstd, gzip), on the web route, none on realtime or `/api`, and the encoder and the deferred CSP sit in the same route chain in front of the proxied answer.
- Not run: `check-caddyfile.sh` (needs docker and the pinned caddy image); the stack check of a gzip asset and an uncompressed `/api` answer.
