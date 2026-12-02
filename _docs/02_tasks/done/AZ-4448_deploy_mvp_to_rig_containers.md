# Deploy the MVP to rig (containers behind rig's nginx)

**Task**: AZ-4448_deploy_mvp_to_rig_containers
**Name**: Deploy the MVP to rig (containers behind rig's nginx)
**Description**: A repeatable deploy process that runs the release compose stack on rig and serves drive.zxsanny.com through rig's host nginx
**Complexity**: 5 points
**Dependencies**: AZ-4447, AZ-4420
**Component**: deploy (rig)
**Tracker**: AZ-4448
**Epic**: AZ-3621
**Note**: WAIVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): the static check `deploy/tests/check-rig-bundle.sh` (including the loopback-only port assertion) was deleted; the runbooks and `mvp_exposure_review.md` are the control.

## Owner decisions (2026-12-02)
- The MVP moves from zxstation to rig (`ssh rig`, host `azaion-rig`, Ubuntu 24.04, glibc 2.39). The Cloudflare A record of `drive.zxsanny.com` (proxied) already points at rig.
- Containers built on rig from the repo's Dockerfiles; no OS upgrade of rig; fresh install (new database, new master key and secrets; only the Google OIDC client id and secret carried over, file to file, never printed).
- Rig's host nginx owns 80/443 and terminates TLS; sunnycloud's Caddy listens on loopback only. The agent has no sudo on rig: the nginx vhost and the certificate are the owner's root steps.

## Facts about rig (read-only probes, 2026-12-02)
Docker 29.7 and Compose v5.5 (docker data root `/azaion/ci-cd/docker`, 650 GB free); `/azaion` (652 GB free) and `/azaion-media` (1.4 TB free) are writable by `zxsanny`; the root disk has 28 GB free: nothing large goes there. Port 8080 is taken (Jenkins); other ports in use include 3001, 3005, 8005, 9000, 9200, 18080, 18081. nginx vhosts exist for `*.azaion.com` only. `zxsanny` is in the `docker` group, has no passwordless sudo. Shared host: Forgejo, Woodpecker, tradibit, Jenkins, opencloud run there; do not touch them.

## Outcome
`deploy/rig/` holds the whole process, `_docs/04_deploy/rig_runbook.md` describes it:
1. `compose.rig.yml`: an override of `deploy/compose.yml` (not a copy): `build:` for api, migrate, worker and both decoders with local image tags (the base file's `image:` digest variables get documented placeholder values in the rig env; check how `scripts/ci/check_pinning.py` treats services with `build:`), Caddy published only on `127.0.0.1:${RIG_EDGE_PORT}`, the Caddy network alias for the public host removed (Caddy has no TLS on rig), the `volumes-init` one-shot of `tests/compose.test.yml` (named volumes are root-owned, services run as 10001-10003) and the decoder seccomp profile `deploy/seccomp/decoder.json` (open points F1 and F2 of `backlog/release-compose-open-decisions.md`, decided here for rig), blobs under `/azaion-media/sunnycloud/blobs`, scratch under `/azaion/sunnycloud/scratch`.
2. `Caddyfile.rig`: the release Caddyfile's routing and hardening (raw-URI `/api` matchers, the realtime route, `encode` on the web route only, the CSP of `deploy/compose/csp.txt`) with `auto_https off`, a plain HTTP site on the container port, and `trusted_proxies` for the nginx hop; `deploy/tests/check-caddyfile.sh` gets the checks that pin it (same style as `check_mvp_adapted`, seeded-failure property).
3. `nginx-drive.zxsanny.com.conf`: the vhost for the owner to install: TLS with a certificate for `drive.zxsanny.com`, WebSocket upgrade for `/api/v1/realtime`, no request buffering and no body size limit for uploads, long read/send timeouts, `Host` and `X-Forwarded-*` forwarded, the real client address taken from `CF-Connecting-IP` only from Cloudflare's published ranges (`real_ip_header`, `set_real_ip_from`), proxy to `127.0.0.1:${RIG_EDGE_PORT}`. Cloudflare passes request bodies up to 100 MB: block PUTs are 2 MiB, fine; say so.
4. `rig-secrets.sh`: run on rig, creates every secret file of the release bundle that is missing (fresh random values via `openssl rand`, `master_key_file` as the file holding the path), prints only names and `created`/`kept`, takes the OIDC id and secret from files passed as arguments, never prints a value, refuses to overwrite.
5. `rig-deploy.sh` run from a repo checkout on zxstation: `preflight` (ssh reachable, docker, free space on /azaion, env and secrets present, edge port free, nginx vhost present as a warning), `deploy [SHA]` (default HEAD: `git archive` of the committed tree to `/azaion/sunnycloud/releases/<sha>/` over ssh, build on rig detached with a log and an exit-code file and a 30 s progress watcher, `compose up -d`, wait for health, probe `/` and `/api/v1/server-info` on the loopback port), `status`, `rollback <sha>` (re-up the images of an earlier release, which stay on rig), `logs`. No sudo anywhere. Idempotent. Every ssh uses `BatchMode=yes` and `ConnectTimeout=10`.
6. A static check `deploy/tests/check-rig-bundle.sh` (compose config of base plus override with dummy values, loopback-only Caddy port, no `ports:` on any other service, secrets listed, no `latest` tag, `bash -n` on scripts) wired into `scripts/ci/deploy-tests.sh` and its test.

## Acceptance criteria
- AC1 `docker compose -f deploy/compose.yml -f deploy/rig/compose.rig.yml config` parses with the rig env example; the check passes and fails on seeded copies (a published 0.0.0.0 port, a missing seccomp, a `latest` tag).
- AC2 `Caddyfile.rig` is validated and adapted by the pinned Caddy image; the routing checks of the release file hold for it.
- AC3 `rig-secrets.sh` run twice creates nothing the second time and never prints a value.
- AC4 on rig: all services healthy, `http://127.0.0.1:${RIG_EDGE_PORT}/api/v1/server-info` 200 and `/` serves the web app (parent runs this).
- AC5 after the owner's nginx step: `https://drive.zxsanny.com/` serves the web app and `/api/v1/server-info` answers 200, the WebSocket upgrade reaches the API, a sign-in reaches Google (owner).

## Constraints
Never write to rig outside `/azaion/sunnycloud` and `/azaion-media/sunnycloud`; never touch other containers, nginx, the Windows VM or other users' data on rig. Worker agents never run anything on rig.
