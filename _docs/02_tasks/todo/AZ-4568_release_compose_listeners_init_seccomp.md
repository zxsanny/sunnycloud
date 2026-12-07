# Release compose file: internal listeners on the backend address, volumes-init and seccomp in the base file

**Task**: AZ-4568_release_compose_listeners_init_seccomp
**Name**: Release compose file: internal listeners on the backend address, volumes-init and seccomp in the base file
**Description**: The open points of the release compose file that the docs already settle, built into `deploy/compose.yml`
**Complexity**: 3 points
**Dependencies**: AZ-4447, AZ-4448
**Component**: deploy (release)
**Tracker**: AZ-4568
**Epic**: AZ-3621
**Ref**: backlog `release-compose-open-decisions`

The Problem, Outcome and Code sections below are the backlog item's own; the acceptance checks are this task's ACs.

## Acceptance checks
- AC-1: in `deploy/compose.yml` the api sets `SUNNYCLOUD_INTERNAL_ADDR=172.29.0.2:8081` and `SUNNYCLOUD_OPS_ADDR=172.29.0.2:9090` (containerization.md:39, :150); `sunnycloud healthcheck` probes the ops address it reads, so the healthcheck keeps working.
- AC-2: the `volumes-init` one-shot and the decoders' `seccomp=./seccomp/decoder.json` live in `deploy/compose.yml`; api, worker and both decoders wait for `volumes-init`; `deploy/rig/compose.rig.yml` no longer repeats them.
- AC-3: `docker compose config` parses the base file alone and base + rig overlay with dummy values; the merged rig config differs from the one before this task only by the two listener settings.
- AC-4: `_docs/04_deploy/ci_cd_pipeline.md`'s release bundle list names `initdb.d/` and `seccomp/`; `containerization.md` records the points as settled.
- Not run here: a start of the plain release stack with Caddy on 80/443 (needs a host where those ports are free); the next rig deploy runs the listener change.

## From backlog `release-compose-open-decisions`
# The release compose file: the points the outline leaves open

## Update 2026-12-02 (rig deploy, AZ-4448)
Points 1 and 2 are decided and proven for the rig variant (`deploy/rig/compose.rig.yml`): the `volumes-init` one-shot lets the decoders create their sockets (`doctor`: media worker and decoder ok) and the decoders run under `deploy/seccomp/decoder.json`. `doctor` on rig shows every finding Ok, including `public_url` (https, TLS 1.3, HTTP/2 through Cloudflare and nginx) and `proxy` (a 3 MiB body passed): that closes AZ-4447 acceptance check 3 for a stack behind a host nginx. Still open for the plain release file (`deploy/compose.yml`, Caddy on 80/443): points 3 to 6, and the same `volumes-init` and seccomp lines still have to move into it.

## Scan 2026-12-07 (questions ahead)
No owner decision is left; the doc settles the points the item called open:
- Point 3 (listeners): settled by `_docs/02_document/deployment/containerization.md:39` and `:150` ("8081 ... and 9090 ops: both bound to the API's fixed address on the `backend` network only"). Build it; the healthcheck then probes that address instead of `127.0.0.1:9090`.
- Point 4 (decoder tag): settled by `containerization.md:199` ("every image is pinned by digest except the decoder (a version tag)"); no change.
- Point 5 (bundle list): a doc omission, not a decision: add `initdb.d/` and `seccomp/` to the bundle list of `_docs/04_deploy/ci_cd_pipeline.md`.
- Point 6 (digests at release): belongs to the release workflow task, not this item.
Still needed for the acceptance check: one run of the plain release stack (Caddy on 80/443) on a host where those ports are free.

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
