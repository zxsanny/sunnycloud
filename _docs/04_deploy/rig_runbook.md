# Rig runbook (AZ-4448: the MVP as containers on rig, behind rig's nginx)

`https://drive.zxsanny.com` is served from the host `rig` (ssh alias `rig`, Ubuntu 26.04 since 2026-12-19, OpenSSL 3.5, so Cloudflare can reach nginx with a post-quantum key exchange): the release compose stack of `deploy/compose.yml` plus the override `deploy/rig/compose.rig.yml`, built on rig from the repository's own Dockerfiles. Rig's host nginx owns ports 80 and 443 and the certificate; sunnycloud's Caddy listens on rig's loopback only. Fresh install: a new database, a new master key and new secrets; only the Google OIDC client id and secret are carried over from zxstation (`secrets-dev/oidc_client_id`, `secrets-dev/provider_oidc_client_secret`), file to file, never printed. The MVP on zxstation (`mvp_runbook.md`) is a separate stack; this runbook does not touch it.

Rig is shared (Forgejo, Woodpecker, tradibit, Jenkins, opencloud): nothing outside `/azaion/sunnycloud`, `/azaion-media/sunnycloud` and the project `sunnycloud` of Docker is written, no other container or the nginx configuration is touched, and no script uses sudo. The agent on rig has no passwordless sudo: the certificate and the nginx vhost are the owner's root steps.

## Files

| What | Where |
|---|---|
| Compose override (build, loopback Caddy port, `volumes-init`, seccomp, secret paths) | `deploy/rig/compose.rig.yml` |
| Caddy's file for rig (the release routing and hardening, plain HTTP on 8088) | `deploy/rig/Caddyfile.rig` |
| nginx vhost for the owner to install | `deploy/rig/nginx-drive.zxsanny.com.conf` |
| Settings of the rig stack (the example) | `deploy/rig/rig.env.example` → `/azaion/sunnycloud/shared/.env` on rig |
| Secret files, created on rig | `deploy/rig/rig-secrets.sh` → `/azaion/sunnycloud/shared/secrets/` |
| Deploy, status, rollback, logs, run from a checkout on zxstation | `deploy/rig/rig-deploy.sh` |
| Static check, by hand (no CI check since AZ-4457 removed `deploy/tests/`) | `caddy validate` of `deploy/rig/Caddyfile.rig` and `docker compose config -q` of `deploy/compose.yml` with `deploy/rig/compose.rig.yml` (step 1 of the first install) |

On rig:

```
/azaion/sunnycloud/releases/<sha>/   git archive of the committed tree (deploy/, src/, ...) and .rig-release (commit, commit time)
/azaion/sunnycloud/shared/           .env, secrets/ (0700), last-good, previous-good, current
/azaion/sunnycloud/scratch/          scratch of decoder-general (SCRATCH_PATH)
/azaion/sunnycloud/logs/             build-<sha12>.log, .exit (exit code), .pid
/azaion-media/sunnycloud/blobs/      the blob volume (BLOB_PATH), owned by uid 10001 after the first `up`
/azaion-media/sunnycloud/db/         the database's files (DB_PATH), owned by the postgres user (uid 999); see "Database folder"
```

Compose project `sunnycloud`; images `sunnycloud-api`, `sunnycloud-worker`, `sunnycloud-decoder`, tagged with the first 12 characters of the commit (never `latest`); Docker's data root (`/azaion/ci-cd/docker`, 650 GB free) holds the images and Caddy's volumes. The root disk of rig (28 GB free) gets nothing large.

## Decisions made for rig

- **F1, `volumes-init` (open point 1 of `backlog/release-compose-open-decisions.md`)**: the one-shot of `tests/compose.test.yml` is part of the override. It runs as root with only CHOWN and FOWNER, no network, a read-only root; it gives `BLOB_PATH` to uid 10001 and opens the two socket volumes and the scratch folder (sticky, world-writable) to the services that run as 10001, 10002 and 10003. The api, worker and both decoders wait for it. Rig gives no sudo, so a hand `chown` is not possible; the Docker group is the way.
- **F2, seccomp (open point 2)**: both decoders load `deploy/seccomp/decoder.json` (Docker's default profile minus `ptrace` and `process_vm_*`), as the dev and test stacks do. The path is relative to `deploy/` and the file is in the release archive.
- **Settled in the base file (AZ-4568, 2026-12-07)**: `volumes-init` and the decoder seccomp profile now come from `deploy/compose.yml`; the api's `:8081` and `:9090` answer on its backend address `172.29.0.2` only (the healthcheck follows), from the first rig deploy after that commit. The decoder image tag is local on rig, so moot here. The release file's digests are placeholders in `rig.env` and are never pulled.
- **Secret modes**: the secret files are 0444 in a 0700 folder. Compose file secrets keep the host owner, the containers read them as uids 10001, 10002 and 999, and without sudo the owner of the files cannot be changed; the folder mode keeps other host users out, and each file is mounted only into the services that need it.
- **Client address**: nginx replaces `X-Forwarded-For` with the address it resolved (`CF-Connecting-IP`, believed only from Cloudflare's published ranges, listed in the vhost with their date, 2026-12-02). Caddy believes that header only from the gateway of its Docker network, `172.29.1.1`: the first address of the fixed subnet `172.29.1.0/24` of the release file, from which docker-proxy (or the DNAT of a loopback connection) reaches Caddy. Caddy hands the client address on as the one `X-Forwarded-For` value, and the api trusts Caddy's address `172.29.1.2/32` (`SUNNYCLOUD_TRUSTED_PROXIES`).
- **No public alias on rig**: Caddy has no TLS here, so the network alias of the release file is dropped. The api's `doctor` public-URL probe goes out to Cloudflare and back through nginx instead.
- **Edge port**: `RIG_EDGE_PORT=18090` (free on 2026-12-02; 18080 and 18081 are taken). The port is in `rig.env` and in the vhost (`proxy_pass`); keep the two equal by hand (no check reads both since AZ-4457: compare `grep -n RIG_EDGE_PORT deploy/rig/rig.env.example` with `grep -n proxy_pass deploy/rig/nginx-drive.zxsanny.com.conf`), and `preflight` fails when another process holds it.
- **Version**: `SUNNYCLOUD_VERSION=0.0.0-dev` (the non-release form: the web client then keeps its package version and no minimum-version gate refuses it). Set a strict `MAJOR.MINOR.PATCH` in `shared/.env` for a numbered build.
- **Vault on (owner decision 2026-12-19)**: the api image is built with `FEATURES=vault` (`compose.rig.yml`), so drive.zxsanny.com serves the vault page and its routes before the outside security review (OPERATOR_TODO N20). If that review changes the vault format, files kept in the vault may have to be added again.
- **One build per image**: `migrate` and `office` share the api image and `decoder-interactive` the decoder image (the same `build:` mapping); the script builds `decoder-general`, `api` and `worker`, one after the other, so the shared host is not loaded by three compiles at once.

## First install, in order

1. Check the bundle on zxstation by hand (no rig needed; CI no longer checks it, AZ-4457): `docker run --rm -v "$PWD/deploy/rig/Caddyfile.rig:/etc/caddy/Caddyfile:ro" caddy:2 caddy validate --config /etc/caddy/Caddyfile` (the image `deploy/compose.yml` pins), then `RIG_REVISION=check RIG_TAG=check RIG_BUILD_TIMESTAMP=0 RIG_BUILD_DATE=check docker compose --env-file deploy/rig/rig.env.example -f deploy/compose.yml -f deploy/rig/compose.rig.yml config -q` (the four `RIG_*` values are what `rig-deploy.sh` sets from `.rig-release`), and the edge port check of "Decisions made for rig".
2. `deploy/rig/rig-deploy.sh init --oidc-id-file secrets-dev/oidc_client_id --oidc-secret-file secrets-dev/provider_oidc_client_secret`. Creates the folders, copies `rig.env.example` to `shared/.env` when it is missing, creates the secret files (names and `created`/`kept` only), puts the client id into `.env`. Run it twice: the second run prints only `kept`. Optional, advised before the first setup: on rig add `SUNNYCLOUD_ALLOWLIST_EMAILS=<owner address>` to `shared/.env`.
3. `deploy/rig/rig-deploy.sh preflight`: ssh, Docker, Compose 2.24 or newer, free space (40 GiB; `RIG_MIN_FREE_GIB`), env and secrets, the edge port free. A missing nginx vhost is only a warning.
4. `deploy/rig/rig-deploy.sh deploy` (the commit of `HEAD`, or `deploy <sha>`). **The first build is long**: the decoder compiles libheif, libvips and ffmpeg (about 25 minutes), and the api and worker compile Rust. The build runs detached on rig (`nohup setsid`, `logs/build-<sha12>.log` and `.exit`); the script prints a line every 30 s with the log size, the age of the last write and the last line, and says PROGRESSING, QUIET, STALLED (no new output for `RIG_STALL_TICKS` polls, default 8 = 4 minutes), DEAD (process gone, no exit file), FAILED or DONE. A dropped ssh or a stopped script does not stop the build: run `deploy <sha>` again to follow it. When the images exist, a second `deploy` of the same commit skips the upload and the build and only `up`s. When the build failed, a second run starts it again and BuildKit's cache makes the finished layers free.
5. The script then runs `compose up -d --no-build`, waits up to 15 minutes (`RIG_HEALTH_TIMEOUT`) for the six services to be healthy and `migrate` and `volumes-init` to have exited with 0, and probes `http://127.0.0.1:18090/` (200, text/html, with a Content-Security-Policy) and `/api/v1/server-info` (200). Only then `shared/last-good` becomes this commit (and the one before moves to `previous-good`).
6. `deploy/rig/rig-deploy.sh status`: the releases, `compose ps`, free space, the two probes.

The stack is now reachable on rig's loopback only. The public name works after the owner's steps below.

## The owner's steps (root on rig)

**Cloudflare**: the A record of `drive.zxsanny.com` (proxied) points at rig already. SSL/TLS mode must be Full or Full (strict), not Flexible (Flexible talks plain HTTP to port 80, which only redirects). Cloudflare passes request bodies up to 100 MB on the Free and Pro plans; the clients upload blocks of 2 MiB, so the vhost's unlimited body size is not a problem there.

**The certificate** (certbot layout `/etc/letsencrypt/live/drive.zxsanny.com/`, which the vhost names). Pick one:

- DNS-01, no nginx needed first: `sudo certbot certonly --manual --preferred-challenges dns -d drive.zxsanny.com` (add the TXT record in Cloudflare when asked; renewal is manual), or with the certbot Cloudflare plugin and an API token limited to this zone (`sudo certbot certonly --dns-cloudflare --dns-cloudflare-credentials /root/.secrets/cloudflare.ini -d drive.zxsanny.com`; renews by itself).
- HTTP-01 (works through the proxied record because `/.well-known` is passed on): install the marked port-80 block of the vhost alone first, then ask for the certificate:
  `sed -n '/BEGIN port-80/,/END port-80/p' deploy/rig/nginx-drive.zxsanny.com.conf | sudo tee /etc/nginx/sites-available/zz-drive.zxsanny.com.conf` · `sudo ln -s ../sites-available/zz-drive.zxsanny.com.conf /etc/nginx/sites-enabled/` · `sudo mkdir -p /var/www/certbot` · `sudo nginx -t && sudo systemctl reload nginx` · `sudo certbot certonly --webroot -w /var/www/certbot -d drive.zxsanny.com`. (The whole file replaces this one in the next step.)

**The vhost**: `sudo install -m 644 deploy/rig/nginx-drive.zxsanny.com.conf /etc/nginx/sites-available/zz-drive.zxsanny.com.conf`, `sudo ln -sf ../sites-available/zz-drive.zxsanny.com.conf /etc/nginx/sites-enabled/zz-drive.zxsanny.com.conf`, `sudo nginx -t && sudo systemctl reload nginx`. The vhost only adds the server name `drive.zxsanny.com`, two `map` variables and a log format of its own names; its log writes `TOKEN` in the place of the token of a share link (2026-12-24), as Caddy's does; the `*.azaion.com` vhosts are not touched. Refresh the Cloudflare ranges from `https://www.cloudflare.com/ips-v4` and `ips-v6` every few months (a stale list only gives a wrong client address).

**Why `zz-` and no `http2`** (review of 2026-12-02): rig's nginx (1.24) sets no `default_server` anywhere (checked), so the vhost that loads first answers unknown names; `sites-enabled` loads alphabetically (`azaion-*` first), and the `zz-` name keeps ours last so unmatched hosts keep going where they go today. The `http2` listen flag is left out: in nginx 1.24 it is merged per socket and would switch HTTP/2 on for the other vhosts on 443; Cloudflare talks HTTP/1.1 to the origin anyway.

**Things to know**: every `deploy` recreates the `db` and `caddy` containers (their bind mounts live in the release folder, so the config hash changes): a short Postgres restart, the data stays in `DB_PATH`. The first build is long and loads the host (`-j 8` in the decoder build, cargo on all cores): run it when tradibit is quiet. No docker prune job was found on rig (`/etc/cron*`, timers; Jenkins and Woodpecker jobs were not searched): the `sunnycloud-*:<sha>` images are the rollback and must not be pruned. Back up `shared/secrets/master_key` by hand after the first `init`: nothing automatic does it, and without it the stored files are unreadable.

**Check** (AC5): `https://drive.zxsanny.com/` serves the web app; `/api/v1/server-info` answers 200; sign in reaches Google and returns. First admin: while no account exists the server prints a one-time setup token once in the api log (`rig-deploy.sh logs api 300`); the owner reads it there. Google's redirect URI is `https://drive.zxsanny.com/api/v1/auth/providers/oidc/callback`, the one the MVP already has registered for this host.

## Later deploys, rollback, logs

- `rig-deploy.sh deploy [sha]` as above; a release stays on rig with its images. The old releases are not pruned automatically; remove one by hand (`rm -rf` of `releases/<sha>` and `docker image rm sunnycloud-{api,worker,decoder}:<sha12>`) only for a sha that is neither `last-good` nor `previous-good`.
- Before `up`, a deploy packs the setup for lending computers (AZ-4757) from its own api image into `shared/lend/`; Caddy hands the
  folder out at `/lend/` (`lend.sh`, `sunnycloud-storage-machine.tar.gz`), so nobody has to be given a file.
- `rig-deploy.sh rollback [sha]` re-ups an earlier release (default `previous-good`) from its kept images, with no build. A release that applied a database migration cannot be rolled back this way: the api refuses an older schema and the way back is a restore (`deployment_procedures.md`).
- A failed deploy leaves the running stack as it was while the build fails; once `up` has started, a failed health wait prints how to roll back and does not roll back by itself.
- `rig-deploy.sh logs [service] [lines]`, `rig-deploy.sh status`.
- The replication admin role (AZ-4518, decision D24): every deploy runs the one-shot `db-roles` before `migrate`; it applies `postgres/initdb.d/20-replication-admin.sql` as the database superuser (idempotent; a NOLOGIN role, the schema `sc_replication` and four functions, no login and no slot until a data server joins). The first deploy that carries it also adds `max_slot_wal_keep_size` (default `2GB`, `DB_SLOT_HISTORY_CAP` in `.env` to change it) to the database's start settings, so Compose recreates the `db` container: announce the short outage, and roll it out only with the owner's OK. The same release turns on the database's TLS for replication (decision D25): the one-shot `db-tls` makes the key and certificate once (volumes `db_tls_key`, `db_certs`), and `db` reads `postgres/pg_hba.conf` (replication only through the API's tunnel). The application's own connections stay as they are.
- Data servers (AZ-4521): rig needs no step for them; `docker compose exec api sunnycloud admin data-servers` lists their status, and `admin key-gate-override --key-id <id> --yes` lets a key rotation go ahead without a data server that has not confirmed the key (`deployment_procedures.md` §Data servers). The outside check-in (D14) is optional: to turn it on, put the address in `secrets/check_in_url`, add it to the `secrets:` list and to `api`'s secrets, and set `SUNNYCLOUD_CHECK_IN_URL_FILE: /run/secrets/check_in_url` (a compose change; deploy as usual).
- Never run `docker compose down -v` or `docker volume rm` on this project: the database (`DB_PATH`) and the blobs (`BLOB_PATH`) are the data. The master key (`shared/secrets/master_key`) must be backed up separately from the data, in two places (`environment_strategy.md`, master-key backup rule).

## PostgreSQL 18.7 (loop 54, for the next release)

- The live database runs 18.6 until the next deploy, which starts it on 18.7: the usual short restart, no dump and no migration. Checked
  2026-12-29 on a throwaway copy: a folder written by 18.6 opens under 18.7 with the same rows, and every btree index passes `amcheck`.
- No index has to be rebuilt. The release notes ask for it only after bugs in GIN, GiST and `bpchar` indexes or after
  `REINDEX CONCURRENTLY`; the migrations have no such index and nothing in the repository runs that command.
- The way back is the release before: 18.6 and 18.7 use the same file format. Not tried here.
- A joined data server runs its copy on the same image. PostgreSQL advises to update the copies before the main database. The two
  versions side by side were not tried here.

## Database folder (owner decision 2026-12-23)

The database's files are `DB_PATH=/azaion-media/sunnycloud/db`, on the same disk as the blobs, no longer the Docker volume
`sunnycloud_pgdata` on `/azaion`.

- Compose does not create the folder: when `/azaion-media` is not mounted, `db` fails to start instead of starting an empty
  database. Mount the disk, then `docker start sunnycloud-db-1` (or `rig-deploy.sh deploy` of the running commit).
- A release from before the move would start on the old copy in the volume. `rig-deploy.sh` refuses such a release; `6750cf14` and
  `b07f19fb` on rig have the `DB_PATH` lines added by hand (the one difference from their git archive).
- The old copy stays in `sunnycloud_pgdata` for now. Its `PG_VERSION` is renamed, so PostgreSQL does not start on it by accident.
- Moved 2026-12-23, 08:21 to 08:22 UTC, under the running release `6750cf14`: the copy compared identical to the stopped original, the
  row counts of all 40 tables are the same, `doctor` 20 checks ok, the public pages answer. Dump before it:
  `db-before-disk-move-20261223T082113Z.dump` (read back in full). Not tested: a signed-in walk, a reboot of rig.
- The dumps in `/azaion/sunnycloud/backups` are now on the other disk than the database. They are made by hand before a deploy.

## Import a folder into someone's files (AZ-4718)

For a large one-time copy, for example ~400 GB from Google Drive: fetch it onto rig first, then import it as uploads. The
import is not a sync: re-run it to pick up files added or changed since (files already there are skipped by size and
modification time).

1. As the owner, fetch with `rclone` into a folder outside the release (`rclone config` once for the Google account):
   `rclone copy gdrive: /srv/sunnycloud-import/gdrive --progress --transfers 8`. Make it readable by the api user (uid
   10001): `chmod -R a+rX /srv/sunnycloud-import`.
2. Find the person's account id: `docker compose --env-file <shared>/.env -f deploy/compose.yml -f deploy/rig/compose.rig.yml exec api sunnycloud admin user list`.
3. Run the import as a one-off api container with the folder mounted read-only, beside the running stack (same
   secrets, same database):
   `docker compose --env-file <shared>/.env -f deploy/compose.yml -f deploy/rig/compose.rig.yml run --rm --no-deps -v /srv/sunnycloud-import/gdrive:/import:ro api admin import /import --account <id> --into "Google Drive"`.
   It prints the plan first (files to write, bytes, already there, skipped), then a progress line every 2 s. Links are
   not followed; skipped entries are listed with their reason at the end. A refusal for space names the bytes needed and
   free: raise the quota (`admin user set-quota`) and run again. Ctrl-C stops after the file under way; running the same
   command again continues.
4. The person's devices download the files as they would another device's uploads; a waiting device sees them within a
   minute.

## Not verified without rig (for the first run)

The database's `postgres/pg_hba.conf` and `postgres/initdb.d/*` readable by uid 999 in the rig checkout (world-readable, mode 0644; PostgreSQL does not start without the rules file, decision D25); The edge port really free; the build on rig (toolchain downloads, time, disk); `compose up` with the file secrets and the 0444 modes (postgres and the api start); `volumes-init` giving the blob folder to uid 10001; the decoders creating their sockets under the seccomp profile; the Caddy health probe (`curl` or, failing that, `wget`, inside the Caddy image); the docker-proxy peer address of Caddy being `172.29.1.1` (if the api's log shows every client as `172.29.1.1`, the trusted range in `Caddyfile.rig` is wrong: the check is a request with a forged `X-Forwarded-For` through the loopback port, which must not change the address the api logs, and one through nginx, which must); `doctor`'s `public_url` and `proxy` findings (open item AZ-4447 acceptance check 3: they run here the first time); nginx's `http2` listen parameter on rig's nginx version (1.25.1 or newer prints a deprecation warning only); the WebSocket upgrade through Cloudflare and nginx.

## Status (2026-12-02)

First deploy of `47dd3417614c` (commit of the bundle): `init` twice (second run created nothing), `preflight` all PASS, `deploy` built the three
images in about 5 minutes (warm BuildKit cache for the base layers; the 25 minutes of the estimate were pessimistic) and all 8 services were
healthy. Checked on rig's loopback (`127.0.0.1:18090`): `/` 200 with the CSP, `/api/v1/server-info` 200 without one, `/API/x`, `/%61pi/x` and
`//api/x` answer with the web app and the CSP, the WebSocket upgrade on `/api/v1/realtime` reaches the API (401 without a session), the
providers list shows `oidc` with `setup_required: true`, and Caddy listens on `127.0.0.1:18090` only. Open: the owner's root steps (certificate
and nginx vhost), then AC5 through `https://drive.zxsanny.com/`; the forged-`X-Forwarded-For` test; the first admin's setup token (api log).
Owner root steps done 2026-12-02 (certificate for `drive.zxsanny.com` by certbot HTTP-01, valid to 2027-03-02; vhost `zz-drive.zxsanny.com.conf`).
Checked from outside through Cloudflare: `https://drive.zxsanny.com/` serves the web app (200, CSP), `/api/v1/server-info` 200,
`/api/v1/auth/providers` lists `oidc` with `setup_required: true`, `/API/x` serves the web app, the WebSocket upgrade reaches the API (401 without
a session), `http://` answers 301 to `https://`. Not yet checked: a Google sign-in and the first admin (the one-time setup token is in the api
log: `deploy/rig/rig-deploy.sh logs api 300`), the forged-`X-Forwarded-For` test, `master_key` backup.

First admin created by the owner (2026-12-02: `/api/v1/auth/providers` reports `setup_required: false`). `doctor` on rig (`docker exec sunnycloud-api-1 sunnycloud doctor`): every
finding Ok: database, master key, blob volume, media worker with decoder, identity provider `oidc` with its callback URL, `public_url` (https, resolves,
TLS 1.3, HTTP/2) and `proxy` (1 trusted range; a 3 MiB body passed the reverse proxy). The backlog item `mvp-doctor-public-url-and-proxy` is closed by this.

Redeployed 2026-12-03 with `b33a159` (CI green on that commit): all 8 services healthy, `doctor` 18 checks ok and none failing, `/`,
`/api/v1/server-info` and the providers list answer through `https://drive.zxsanny.com/`, the WebSocket upgrade reaches the API; the owner
confirmed Google sign-in. Rollback target: `47dd341`. Preflight now ignores our own running networks (`4f22956`). Not tested after the
redeploy: a file upload. Master key: the owner confirmed a second copy of
`shared/secrets/master_key` on 2026-12-03 (base64, kept by the owner outside git; the agent never read it). Restore:
decode that copy back into the same path (32 raw bytes, mode 0444 inside the 0700 `secrets/` folder).

Redeployed 2026-12-14 with `dcfd90c` (CI green on that commit), so that the phone apps' sign-in page `/app-sign-in` is served: all 8
services healthy, `doctor` 18 checks ok (one `media_worker` failure in the first half minute, while the new worker was starting; ok on
the second run), `/`, `/api/v1/server-info`, the providers list and `/app-sign-in` answer through `https://drive.zxsanny.com/`, and the
web bundle holds the app sign-in page. The release applied database migrations, so `rollback` cannot go back to `b33a159`: the way back
is a restore of `/azaion/sunnycloud/backups/db-before-dcfd90c-20261214T081841Z.dump` (custom format, read back in full before the deploy;
same machine as the database, so it covers a bad upgrade and not a lost disk). Not tested yet: a sign-in and an upload after the deploy.

Sign in with Apple (added 2026-12-14, live the same day with `cb44d60`). The release now mounts `secrets/apple_p8`, so an existing install needs
`rig-deploy.sh init` once before the next deploy (it creates the empty file; preflight fails without it). To turn it on: `init
--apple-key-file <the .p8>`, set `SUNNYCLOUD_APPLE_CLIENT_ID`, `SUNNYCLOUD_APPLE_TEAM_ID` and `SUNNYCLOUD_APPLE_KEY_ID` in the shared
`.env`, deploy. Set the three together with the key: with only some of them the server refuses to start.

**People who leave (AZ-4824).** Every 6 hours the server asks Google whether each person's sign-in is still valid. When Google
refuses, their sessions, phones and desktops end; the account, files and public links stay. Admin page → Users shows "Confirmed",
"Refused by the provider" or "Not checked". What to know:

- People who signed in before this version are "Not checked" until their next sign-in. Google then shows its consent page each time.
- A person who removes sunnycloud from their own Google account, or disconnects a Drive import that uses the same Google client, may
  have to sign in once more. Nothing is lost.
- To let a refused person in: they sign in with Google again, or an admin presses "Let back in".
- Another interval: `SUNNYCLOUD_SIGN_IN_CHECK_INTERVAL=1h` in the shared `.env`. Off: `SUNNYCLOUD_OIDC_SIGN_IN_CHECK=off`. Another
  OpenID provider is checked only with `=on`; first make sure its `offline_access` tokens outlive the browser session, or the check
  signs everybody out. A provider that replaces its token at each use may sign a person out when an answer is lost.
- After a change of the master key, keep the old key at least one check interval: the kept tokens move to the new key as they are used.
- The release adds a table, so `rollback` cannot go back past it: the way back is a restore.

To replace the Google secret or the Apple key later: `rig-deploy.sh replace-secrets`, steps in `secrets.md`.

The key and the three settings are in the store (`apple_p8`, `apple.env`; `scripts/dev/secrets-install.sh` writes them into
`secrets-dev/`). Once the three settings are in the shared `.env`, a `rollback` to a release older than `e140bcb` does not start
until they are removed: it has the settings but mounts no key, and the server refuses a partly set provider.

Checked after that deploy: `doctor` 19 checks ok; the providers list has `oidc` and `apple`; Apple's authorize page accepts the
Services ID and return URL. Apple's token endpoint answers a made-up code with `invalid_grant`, which proves nothing about the key:
it gives a wrong key or key id the same answer (tried 2026-12-23). The shared `.env` from before the three settings is `.env.before-apple`. Not tested yet: a real sign-in and upload.

Redeployed 2026-12-14 with `6b840cd` (the web app plays videos, AZ-4633; no database changes): `doctor` 19 checks ok a minute after
(the usual `media_worker` failure in the first seconds), the public pages answer and the served script holds the player.

Redeployed 2026-12-22 with `a7053d60` (the server limit slider, AZ-4738; no database changes; reported by the loop 15 session): `doctor`
20 checks ok (the usual `media_worker` failure in the first seconds), the public pages answer and the served script holds the slider.
Not tested: a signed-in change of the limit on the live site. No CI run was listed for that commit; its checks ran locally. The lent
computers (AZ-4739 to AZ-4745) are not on rig.

Redeployed 2026-12-22, 15:15 UTC, with `b07f19fb` (one shared space over all lent disks AZ-4746 to AZ-4752, with the lent computers
AZ-4739 to AZ-4745; several vaults AZ-4754; Drive import with four files at once AZ-4755; before it the import fix `cd9f9681`). CI green
on the same code (`9a69b057`). `doctor` 20 checks ok (the usual `media_worker` failure in the first seconds), the public pages answer,
the WebSockets of lent computers and data servers reach the API (403 without a token; 502 before this release). The release applied five
database migrations, so `rollback` cannot go back to `cd9f9681`: the way back is a restore of
`/azaion/sunnycloud/backups/db-before-b07f19fb-20261222T151447Z.dump` (read back in full; same machine as the database). A Drive import
was running: after a deploy it goes on by itself when the lease of the old server ends, up to ten minutes later. Not tested: a signed-in
walk on the live site, a real lent computer in another home.
The setup file for lent computers was packed from this image (`dist/sunnycloud-storage-machine.tar.gz` in the checkout, program
`0b2ecf9f6dc9`; checked: it unpacks, starts, reaches the live server, and a made-up join code is refused).

Redeployed 2026-12-22, 17:02 UTC, with `6750cf14` (lend a disk with one command AZ-4757; the import's button says Stop import). CI green
on that commit; no database changes, so `rollback` to `b07f19fb` works. `doctor` 20 checks ok; `/lend/lend.sh` is the committed file and the
packed program downloads through the public address (Cloudflare does not cache it); the one command, run on zxstation with a made-up code,
downloads, starts and is refused by the live server as it should be. Backup before it: `db-before-6750cf14-20261222T170112Z.dump`. Not
tested: a join with a real code on the live site.

Redeployed 2026-12-23, 13:10 UTC, with `ef7cea45` (live editing of text files AZ-4764 to AZ-4770; the vault as a folder, with Download all
AZ-4759, AZ-4761; right-click menus AZ-4762; mail about a shared vault AZ-4758, off until the mail account exists; the Office process
AZ-4771; 500,000 files per Drive import; the new logo; Bun without Node). All checks ran green on zxstation; GitHub's run of the commit was not
finished. The build on rig overloaded the UPS and rig lost its power at 12:54 UTC (`_docs/gotchas/rig-ups-overload-during-build.md`);
the old release came back by itself, PostgreSQL recovered from its log. The api and worker images were then built on zxstation, see "Build
on zxstation". After the switch: 11 services healthy, the public pages answer, the live-edit sockets reach the API (401 without a
session), the API reaches the Office process. Two database migrations, so `rollback` cannot go back to `6750cf14`: the way back is a
restore of `/azaion/sunnycloud/backups/db-before-ef7cea45-20261223T130758Z.dump` (read back in full). Not tested: a signed-in walk.

Redeployed 2026-12-24, 09:41 UTC, with `c3c7b101` (branch `hotfix/look-and-feel`: the live `ef7cea45` plus loop 37 only, icon buttons and
folder tiles on the Files page). The rest of `dev` is not live: it holds an unfinished upload link, five migrations, and longer vault names
that wait for the updated phone app (D73). Web checks green on that commit (types, lint, 1,545 unit tests, 24 browser specs); GitHub CI did
not start (`startup_failure`). Api and worker built on zxstation; the decoder did not change, so its image of `ef7cea45` got the new tag.
11 services healthy, the public page serves the new script. No database changes: `rollback` to `ef7cea45` works. Backup:
`db-before-c3c7b101-20261224T094021Z.dump` (read back in full). Not tested: a signed-in walk.

Redeployed 2026-12-26, 15:31 UTC, with `2882713e` (branch `hotfix/office-editors`: the live `c3c7b101` plus loops 28 and 29 only, Excel and
Word files edited together in the browser, AZ-4771 to AZ-4777), at the owner's word ("Release the editors now"). The rest of `dev` still
waits for the updated phone app (D73). Tests of that commit green before (server, web, browser, Word engine). Only the api image was built,
on rig under a CPU limit (next section); no crate of the worker or the decoder changed, so their images of `c3c7b101` got the new tag. The
site answered 502 for about 14 seconds. 11 services healthy, `doctor` all ok (the usual `media_worker` failure in the first seconds), the
Office process healthy, the public page and the 9 editor files it loads are the ones of the new image, no error in the logs of the first
two minutes. No database changes: `rollback` to `c3c7b101` works. Backup: `db-before-2882713e-20261226T153057Z.dump` (read back in full).
Not tested: a signed-in walk that opens a Word and an Excel file.

Redeployed 2026-12-27, 05:37 UTC, with `88a3716f` (all of `dev`), at the owner's word ("Release it to prod"): upload links, files up to
500 GiB, vault names of 256 letters, folders first in the photo grid, leavers losing access, the activity log. The wait for the phone app
(D73) ended because nobody opens a vault in it (N31). GitHub CI green on that commit. Only the api image was built, on rig (next section);
the worker and the decoder differ only by two settings they do not read, so their images of `2882713e` got the new tag. The six migrations
were tried on a copy of the live database first (under 0.2 s each, no row lost). The site answered 502 for about 14 seconds. 11 services
healthy, `doctor` all ok, no restarts. **`rollback` cannot go back to `2882713e`**: the way back is a restore of
`/azaion/sunnycloud/backups/db-before-88a3716f-20261227T053048Z.dump` (read back in full), and it loses what was uploaded since. Everyone
signs in with Google once more. Not tested: a signed-in walk, and whether the Google app is published (in "Testing" people sign in weekly).

Redeployed 2026-12-27, 09:42 UTC, with `e7a4d54a` (AZ-4928), at the owner's word ("release it to prod"): the server's and the worker's
own TLS connections use `aws-lc-rs` and offer a post-quantum key exchange first. No migration, no change below `deploy/`. GitHub CI green on
that commit and on `4adb9941`, which adds only notes. The api and worker images were built on rig (next section): 24 minutes, 340 W and 66 C
on processor 1 at most, slowed while another job used the graphics card. The decoder does not use the library, so its image of `88a3716f`
got the new tag. The site answered 502 for about 14 seconds. All services healthy, no restarts, row counts unchanged, the public page equals
the image. The first `doctor`, half a minute after the start, reported one of two workers with a failing decoder self-check; a minute later
all ok (most likely the new worker's first report, sent before its decoders were ready). `rollback` to `88a3716f` is possible: same schema,
images still on rig. Backup: `/azaion/sunnycloud/backups/db-before-e7a4d54a-20261227T094143Z.dump` (read back in full). Not tested: a
signed-in walk (sign-in with Google and Apple, an upload, the Google Drive import).

Redeployed 2026-12-27, 13:18 UTC, with `e9100d7e` (AZ-4937, AZ-4931 to AZ-4934), at the owner's word ("release it to prod"): Excel and
Word files of a vault open in the browser, zip files, drag and drop, MTS camera videos. GitHub CI green on that commit. All three images were
built on rig (next section): about 30 minutes, 315 W and 69 C on processor 1 at most. One migration, tried on a copy of the live database
first (0.15 s, no row lost, its way back works); it queued 1277 posters and 1277 conversions of stored MTS clips (185 GB), which start at
14:18 UTC. The update waited 25 minutes: another project's 12 GB `docker save` held the disk of the live Docker at 100 %, and one container
took minutes to start. The site answered 502 for about 20 seconds. All services healthy, no restarts, row counts unchanged, the public page
equals the image's. Backup: `db-before-e9100d7e-20261227T125714Z.dump`.

Redeployed 2026-12-27, 15:24 UTC, with `2996ddbd` (loop 47), at the owner's word ("release it to prod", typed in the loop 47 session): Word
files with pictures open in a vault. Only the api image was built (278 W, 62 C on processor 1 at most); worker and decoder are the images of
`e9100d7e` with a new tag. No migration. GitHub CI: all green except `supply-chain`, red for RUSTSEC-2026-0724 (`zbus`, Linux desktop app only;
no server image contains it). The site answered 502 for about 23 seconds. All services healthy, no restarts, row counts unchanged, the public
page equals the image's, no `Bun.` call left in the served Word code. Backup: `db-before-2996ddbd-20261227T152300Z.dump`.

Redeployed 2026-12-28, 16:45 UTC, with `b450d380` (all of `dev`, loops 48 to 52), at the owner's word ("release it to prod"): deleting old
file versions no longer reads the whole file table (two indexes). The rest since `2996ddbd` is tests, build settings of development and
documents. GitHub CI green on that commit. Only the api image was built, on rig (next section): 13 minutes, 225 W at most; worker and decoder
are the images of `2996ddbd` with a new tag. Two builds before it were stopped by their guard, because CI jobs of other projects took
processor 0 to 102 C and the server to 442 W; the build then waited an hour for them. The two migrations were tried on a copy of the live
database first (10 ms, no row lost, both revert). The site answered 502 for about 15 seconds. All services healthy, no restarts, no error in
the logs, `doctor` all ok, the public page equals the image's. Way back: `sunnycloud migrate revert` twice with the new image, then
`rollback` (not tried on the live site). Backup: `db-before-b450d380-20261228T164445Z.dump` (read back in full). Not tested: a signed-in walk.

## Build on rig under a CPU limit (owner's yes, 2026-12-26)

Building on zxstation is a precaution, not a need. The api image took 9 minutes on rig, at most 246 W for the whole server and 93 C on the
warmer processor. `scripts/dev/rig-run.sh` does not cover it: Docker builds outside the command's own process group.

Since 2026-12-28 `scripts/dev/rig-release-build.sh` does steps 1, 2, 5, 6 and 9 for the api image; steps 3, 4, 7 and 8 are by hand. Its
freeze beside other jobs has not been needed in a real build yet.

1. A builder of its own on the per-user engine: `docker buildx create --name <n> --driver docker-container --driver-opt
   cpu-period=100000 --driver-opt cpu-quota=200000`. Check `/sys/fs/cgroup/cpu.max` in its container before building.
2. Every 3 seconds read `upsc eaton ups.load` and the heat, and set `docker update --cpu-quota` on that container by the marks of
   `rig-run.sh`: more below 290 W, half from 330 W or 88 C, stop at 375 W or 98 C (`docker pause` first, then end the build). At most 8
   cores (owner, 2026-12-26: less heat).
3. `docker save | docker load` from the per-user engine into the live one, compare the layers, tag unchanged images, then deploy. On rig itself
   `rig-deploy.sh` needs `RIG_SSH` set to a small script that drops ssh's options and host and runs the command locally.
4. Remove the builder and the image on the per-user engine.
5. Hold the build on processor 1 (CPUs 8-15 and 24-31), and do it again every 2 seconds for every process of the builder's cgroup
   (`taskset -acp`): each `RUN` step starts without the pin. On 2026-12-27 two builds without this took processor 0 to 102 C.
6. Start only when the server is calm for a minute (below 230 W, graphics card below 60 W), and drop the limit to 5 % while another job
   uses the graphics card: a third build was stopped at 385 W beside other projects' tests. The fourth took 20 minutes, 323 W at most.
7. Build in `/azaion/caches/sunnycloud-release-<sha>`, not in `/azaion/sunnycloud/scratch`: it is the worker's scratch folder, and a new worker logs `leftover scratch entries not
   removed` for a build left there (2026-12-27).
8. Before the update, start the new api image three times (`docker run --rm --network none <image> version`): each under 2.5 seconds, or
   wait. A busy disk turns seconds of 502 into minutes.
9. CI jobs of other projects have no power guard: wait until none runs (`pgrep -f '[/]woodpecker/src'`), below 200 W, for two minutes.
   When they start again, drop to 5 %, and from 330 W `docker pause` the builder until the server is calm: it then adds no load and the
   work is kept. With 5 cores at most the build took 13 minutes (2026-12-28).

## Build on zxstation (owner's go, 2026-12-23)

While rig hangs on the 700 VA UPS, build the images on zxstation; `deploy` finds them on rig and skips its own build.

1. `git archive <sha>` into an empty folder below `src/target/`; set `RIG_TAG` (12 characters), `RIG_REVISION`, `RIG_BUILD_TIMESTAMP` and
   `RIG_BUILD_DATE` as `rig-deploy.sh` does (`.rig-release`), and compare the `build` sections of `docker compose config` here and on rig.
2. `docker compose --env-file deploy/rig/rig.env.example -f deploy/compose.yml -f deploy/rig/compose.rig.yml build --builder
   sunnycloud-release api worker` (a buildx container builder held to 16 threads; `decoder-general` too when the decoder changed).
3. `docker save` both, `docker load` on rig over ssh, compare the layers on both sides.
4. `upsc eaton ups.load` on rig below 80 %, a fresh dump, then `rig-deploy.sh deploy <sha>`.

Mail about a shared vault (AZ-4758, from the release after `6750cf14`). The release mounts `secrets/smtp_password`, which rig does not
have yet: run `rig-deploy.sh init` once before that deploy (it creates the file empty and keeps every other one; preflight fails without
it). Filling it is `share_mail_setup.md`.

Google Drive import (AZ-4722, from the release after `ee168558`). The release mounts `secrets/google_drive_client_id` and
`secrets/google_drive_client_secret`. Rig already holds both, filled (N21, `google_drive_import_setup.md` step 7), so the next
deploy needs no `init`; an install without them needs `rig-deploy.sh init` once (it creates them empty, the import stays off;
preflight fails without them). After that deploy, `doctor` shows `google_drive_import` with the redirect URI.
