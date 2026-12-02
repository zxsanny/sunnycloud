---
kind: queue-item
order: 400
source: batch 158 (AZ-4447 worker report and review F1-F3)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on: owner decisions (seccomp, listeners, decoder tag, initdb) and a release stack run
created: 2026-12-02
scanned:
---
# The release compose file: the points the outline leaves open

## Update 2026-12-02 (rig deploy, AZ-4448)
Points 1 and 2 are decided and proven for the rig variant (`deploy/rig/compose.rig.yml`): the `volumes-init` one-shot lets the decoders create their sockets (`doctor`: media worker and decoder ok) and the decoders run under `deploy/seccomp/decoder.json`. `doctor` on rig shows every finding Ok, including `public_url` (https, TLS 1.3, HTTP/2 through Cloudflare and nginx) and `proxy` (a 3 MiB body passed): that closes AZ-4447 acceptance check 3 for a stack behind a host nginx. Still open for the plain release file (`deploy/compose.yml`, Caddy on 80/443): points 3 to 6, and the same `volumes-init` and seccomp lines still have to move into it.

## Problem
`deploy/compose.yml` (AZ-4447) follows the outline of `containerization.md`; the points where the outline is silent or conflicts
are decisions, and AC 3 of AZ-4447 (a release stack shows `doctor`'s `public_url` Ok) has not run:
1. **No `volumes-init`**: the test stack chowns its socket and scratch volumes (`tests/compose.test.yml:205-214`); the release file has
   none, so the decoder (uid 10003, read-only root, `cap_drop ALL`) may not be able to create its socket. Run the stack, then add a
   one-shot init service or document an install-time `chown`.
2. **Seccomp**: dev and test load `deploy/seccomp/decoder.json`; the release file has the default profile. Ship the file in the bundle
   (`./seccomp/decoder.json` and `security_opt`) or accept and document.
3. **Listeners**: 8081 (internal, bearer token) and 9090 (ops) default to 0.0.0.0 and the api is on `proxy`; the outline says bound to
   the backend address, but `sunnycloud healthcheck` probes `127.0.0.1:9090` in the container. Bind 8081 to `172.29.0.2` and keep 9090
   on loopback if the healthcheck allows, or accept.
4. **Decoder image tag**: `ghcr.io/zxsanny/sunnycloud-decoder:${SUNNYCLOUD_VERSION}` is a mutable tag (the outline's exception, accepted
   narrowly by `scripts/ci/check_pinning.py`); a `DECODER_IMAGE_DIGEST` variable like the api's would pin it.
5. **`initdb.d`** (the roles script) and **`seccomp/`** are not in the release bundle list of `ci_cd_pipeline.md`; `setup_token` and the
   provider secret files must exist (possibly empty) because compose cannot make a secret optional.
6. **Digests**: `API_IMAGE_DIGEST`/`WORKER_IMAGE_DIGEST` are written from `images.lock` at release; the release step does not exist yet.

## Outcome
Each point decided and either implemented or recorded as accepted in `containerization.md`; a release stack run shows `doctor`'s
`public_url` and `proxy` findings Ok without hairpin NAT.

## Code sections
`deploy/compose.yml`, `deploy/tests/check-release-compose.sh`, `_docs/02_document/deployment/containerization.md`, `_docs/04_deploy/ci_cd_pipeline.md`.

## Acceptance checks
The release stack starts, the decoders create their sockets, `doctor` shows `public_url` Ok.

## Needs
The owner's decisions on 2, 3, 4 and 5; a host with Docker and Compose 2.24 or newer and real images for the run.

## Constraints
Nothing here ships before the stack run.
