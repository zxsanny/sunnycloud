# MVP stack runbook (zxstation, `https://drive.zxsanny.com`)

Postgres 18 and Caddy run in Docker (`deploy/compose/compose.mvp.yml`, `deploy/compose/Caddyfile.mvp`). The API, the worker, two decoder-runners (interactive and general lane) and the Office process run as host processes from release binaries. Nothing here is a release bundle: it is the MVP host setup of `_docs/02_document/mvp_roadmap.md` (package A). Exposure facts: `mvp_exposure_review.md`.

## Files

| What | Where |
|---|---|
| Scripts | `scripts/dev/mvp-secrets.sh`, `mvp-up.sh`, `mvp-down.sh`, `mvp-status.sh`, `mvp-web-deploy.sh`, `mvp-cli.sh` (shared code in `mvp-lib.sh`) |
| Secrets and the editable settings (gitignored) | `secrets-dev/` |
| Settings example (committed) | `deploy/mvp/mvp.env.example`; the live copy is `secrets-dev/mvp.env` |
| Data and logs | `/develop/zxsanny/sunnycloud-data/{blobs,scratch-*,run,web}` (`run/<process>.log`, `run/build.log`) |
| Binaries | `/develop/zxsanny/targets/stack/release/` (`CARGO_TARGET_DIR`; `src/target` is not touched) |
| Web site (what drive.zxsanny.com serves) | `/develop/zxsanny/sunnycloud-data/web/current` (`MVP_WEB`), a symlink to the newest of `web/releases/<utc stamp>/` (the last 3 are kept). Caddy mounts the `web` folder at `/srv/web` and serves `/srv/web/current`. Not the checkout: `src/web/dist` is never served. Before a first deploy it is a copy of `deploy/mvp/web-placeholder` |

## Start, check, stop

```bash
scripts/dev/mvp-up.sh       # secrets, build, docker (db + caddy), migrate, key check, 4 host processes, health waits
scripts/dev/mvp-status.sh   # docker state, the four processes with restart counts, media tools found, the three health URLs, free disk; exit 1 when anything is down
scripts/dev/mvp-down.sh     # stops the four systemd units (SIGTERM, 60 s grace each), then docker compose down
```

- `mvp-up.sh` is safe to run twice: a running process is left alone, a published web build is left alone (only a missing one gets the placeholder page), `migrate` and `admin keycheck-init` are idempotent, Caddy is recreated only when its compose config changed. A new binary does not replace a running process: run `mvp-down.sh` then `mvp-up.sh` (`MVP_SKIP_BUILD=1 scripts/dev/mvp-up.sh` skips the build and uses the binaries already in `/develop/zxsanny/targets/stack/release`).
- A change to `deploy/compose/Caddyfile.mvp` (the CSP of `deploy/compose/csp.txt` for instance) reaches the live edge when Caddy is recreated: `mvp-up.sh` does it when the compose config changed, otherwise recreate it, with the operator's OK: `( . scripts/dev/mvp-lib.sh; compose up -d --force-recreate caddy )` (Caddy runs with `admin off`, so `caddy reload` does not work; the recreate takes a few seconds; compose needs `WEB_ROOT`, which `mvp-lib.sh`'s `compose` sets). No CI check reads `Caddyfile.mvp` since AZ-4457 removed `deploy/tests/`; before the recreate, check it by hand: `docker run --rm -e PUBLIC_HOST=drive.zxsanny.com -v "$PWD/deploy/compose/Caddyfile.mvp:/etc/caddy/Caddyfile:ro" caddy:2 caddy validate --config /etc/caddy/Caddyfile` (the image `compose.mvp.yml` pins) and `( . scripts/dev/mvp-lib.sh; compose config -q )`, and compare it by eye with the release file `deploy/compose/Caddyfile` for the hardening it must keep (raw-URI `/api` matchers, 60 s realtime header timeout, one CSP equal to `deploy/compose/csp.txt`, `encode zstd gzip` on the web route only).
- A cold build takes minutes; the script prints progress every 30 s and the full output is in `run/build.log`.
- `mvp-down.sh` keeps the Docker volumes (database `pgdata`, certificates `caddy_data`) and everything under `sunnycloud-data`. Never run `docker compose down -v`: it deletes the database and the certificates.
- Start refuses when less than 50 GiB is free (`MVP_MIN_FREE_GIB`).
- The three health URLs: `http://127.0.0.1:9091/readyz` (API ops; the port is `SUNNYCLOUD_OPS_ADDR` in `secrets-dev/mvp.env`), `http://127.0.0.1:9092/readyz` (worker ops), `https://drive.zxsanny.com/api/v1/server-info` (through Caddy).

## Web deploy (the web app of drive.zxsanny.com)

The site is a copied build, so a build in the checkout (`bun run build`, `src/web/ci/web-ci.sh`, which builds into a temporary folder) never changes it. Deploying is its own step and needs no restart:

```bash
scripts/dev/mvp-web-deploy.sh                      # bun install, wasm build, vite build into a temporary folder, then publish
scripts/dev/mvp-web-deploy.sh --from <folder>      # publish a finished build (a folder with index.html) without building
```

Publishing copies the build to `web/releases/<utc stamp>.partial`, renames it to `web/releases/<utc stamp>`, then points `web/current` at it with one rename (`mv -T`), so a request never sees a half copy; the 3 newest releases stay. The build needs bun, Node >= 22, wasm-pack and the wasm-bindgen CLI as `web-ci.sh` does (`scripts/ci/install-tools.sh`). Roll back by publishing an older release again: `scripts/dev/mvp-web-deploy.sh --from /develop/zxsanny/sunnycloud-data/web/releases/<older stamp>`. `mvp-status.sh` prints what `current` points to.

**One-time move to this layout (AZ-4443).** Before it, Caddy mounted `src/web/dist` of the checkout at `/srv/web`. In this order, with the operator's OK for the restart:
1. `scripts/dev/mvp-web-deploy.sh --from src/web/dist` copies the build that is live now (the site does not change; nothing is built).
2. `MVP_SKIP_BUILD=1 scripts/dev/mvp-up.sh` recreates Caddy (its compose config changed: new mount, new `Caddyfile.mvp`), leaves the running processes alone and waits for the three health URLs.
3. Check: `curl -s -o /dev/null -w '%{http_code}\n' https://drive.zxsanny.com/` is 200; `scripts/dev/mvp-status.sh` exits 0.
Rollback: restore `compose.mvp.yml`, `Caddyfile.mvp` and `mvp-lib.sh`/`mvp-up.sh` from the commit before AZ-4443 and run `mvp-up.sh` again (it mounts `src/web/dist` as before).

## Supervision

api, worker, the two decoder-runners and the Office process run as transient `systemd --user` units `sunnycloud-mvp-<name>.service` (`api`, `worker`, `decoder-interactive`, `decoder-general`, `office`) with `Restart=always`, a restart delay growing from 1 s to 5 s, no start limit and output appended to `run/<name>.log`. Any exit restarts the process: a crash, `kill -9`, or the decoder's deliberate exit 3 after a hostile-class outcome (the worker reports "decoder unreachable" until it is back, a few seconds). systemd never resets the delay step while the unit lives, so after a few restarts every restart waits the 5 s cap; `mvp-down.sh` then `mvp-up.sh` resets it. User lingering is on for this account, so the units survive logout, but they are transient: after a host reboot run `mvp-up.sh`.

```bash
systemctl --user status sunnycloud-mvp-decoder-general.service
journalctl --user -u sunnycloud-mvp-decoder-general.service -n 20
```

The decoder units also get `NoNewPrivileges`, an empty capability set, no network, a read-only root (run and scratch folders writable) and an environment of their own keys only, because the worker refuses a decoder whose self-check fails (`acceptance.md`, "Decoders under systemd are isolated like the container"); a restart of the live stack with an older `mvp-lib.sh` leaves the worker unready. The decoder refuses to start unless `vipsthumbnail`, `vipsheader`, `ffmpeg` and `ffprobe` are on its `PATH`; the units get `PATH=/usr/local/bin:/usr/bin:/bin`. `mvp-up.sh` checks it before starting and `mvp-status.sh` prints the path of each tool.

The `office` unit reads the office files people edit together (contract `22_live_edit/office_process.md`). It has no network, no credentials and at most 4 GB of memory, and the API reaches it over `run/office/office.sock`. Before it listens it starts one engine as a trial: on a kernel without Landlock it stops, with the reason in `run/office.log`. Without it, text files still open and Excel files do not.

## Logs

```bash
tail -f /develop/zxsanny/sunnycloud-data/run/api.log            # also worker.log, decoder-interactive.log, decoder-general.log
docker logs -f sunnycloud-mvp-caddy-1                            # ACME, TLS and access errors
docker logs -f sunnycloud-mvp-db-1
```

## CLI and health report

```bash
scripts/dev/mvp-cli.sh doctor                 # exit 1 on a warning (see the note below)
scripts/dev/mvp-cli.sh admin setup-token      # prints the one-time token while no account exists
scripts/dev/mvp-cli.sh admin invite --admin <admin account id> create   # see `mvp-cli.sh admin invite --help`
```

Expected `doctor` warning on this host: `the decoder image is ~20,000 days old` (`media_worker` check). The host decoder reports no image build date, so the age check reads 1970. It is not a failure and stays until the decoder moves into its container stage (AZ-3863, AZ-3864).

Since batch 151 (AZ-4023) `doctor` also checks the public URL and the proxy. On this host expect one more finding until
the backlog item `mvp-doctor-public-url-and-proxy` is done: `public_url` fails the handshake while Caddy serves the
Let's Encrypt staging certificate (`mvp-up.sh` default), which no system store trusts. (`proxy` stays Ok: `mvp.env`
sets `SUNNYCLOUD_TRUSTED_PROXIES=127.0.0.1/32`.) It does not change how the service runs; no script uses `doctor` as a
gate.

## Certificate: staging now, production later

The default CA is Let's Encrypt **staging**: the certificate is real but untrusted by browsers (use `curl -k` or `--cacert`). To switch:

1. In `secrets-dev/mvp.env` uncomment `ACME_CA=https://acme-v02.api.letsencrypt.org/directory`.
2. `scripts/dev/mvp-up.sh` (Caddy is recreated with the new variable and obtains a production certificate; storage is keyed by CA, so the staging certificate stays unused in `caddy_data`).
3. Check: `echo | openssl s_client -connect 127.0.0.1:443 -servername drive.zxsanny.com 2>/dev/null | openssl x509 -noout -issuer` must not say `(STAGING)`.

Optional: put a contact address into `secrets-dev/acme_email` (a line starting with `PLACEHOLDER` means "no email"). Do this before the production switch if expiry notices are wanted; it changes the ACME account, which is harmless.

Requirements: ports 80 and 443 reachable from the internet (HTTP-01 on 80). With the Cloudflare proxy on, the challenge arrives through Cloudflare and works (shown on the first staging issue); Cloudflare SSL mode must be "Full" or "Full (strict)", and "Full (strict)" works only with the production certificate.

## Google sign-in

The provider is the generic OIDC one with issuer `https://accounts.google.com`. Create the client as in `mvp_roadmap.md` section 8; the redirect URI is `https://drive.zxsanny.com/api/v1/auth/providers/oidc/callback` (printed by `doctor`). Then:

```bash
printf '%s' '<client id>'     > secrets-dev/oidc_client_id
printf '%s' '<client secret>' > secrets-dev/provider_oidc_client_secret
scripts/dev/mvp-down.sh && scripts/dev/mvp-up.sh      # the API reads both at start
```

`mvp-up.sh` warns while either file still starts with `PLACEHOLDER`.

## First account (setup)

Before running it, bind the admin to your Google address: uncomment and edit `SUNNYCLOUD_ALLOWLIST_EMAILS=` in `secrets-dev/mvp.env`, restart. Then:

1. `scripts/dev/mvp-cli.sh admin setup-token` and keep the printed token secret (valid 7 days, one open at a time; running the command again replaces it; it stops working once the first account exists).
2. The sign-in begins with `POST /api/v1/auth/login-attempts` carrying `{"provider":"oidc","return_to":"/","client_kind":"web","setup_token":"<token>"}` (the web setup page is to do this); Google asks for consent and returns to the callback, which creates the first admin.
3. `GET /api/v1/auth/providers` then reports `"setup_required": false`.

After that, accounts need an invite: `scripts/dev/mvp-cli.sh admin invite --admin <admin account id> create`.

## Secrets

`scripts/dev/mvp-secrets.sh` creates `secrets-dev/` (mode 700; files 600, except `postgres_password`, `db_api_url` and `db_migrator_url` at 644 because the Postgres container reads them as uid 999) and never overwrites a file. It never prints values.

**Encrypted store (AZ-4403, owner decision D15).** `deploy/vault/mvp/` holds every secret of `secrets-dev/` except
`master_key_file` (a path), encrypted with SOPS + age for the owner's laptop and zxstation keys (`.sops.yaml`); the names,
modes and how to recreate each are in `deploy/vault/mvp/MANIFEST`. This repository is public: the ciphertext is public
for good, so a leaked age key means rotating every value (`master_key` with `sunnycloud admin rewrap`, keeping the old key
for older backups).
- `mvp-up.sh` runs `scripts/dev/secrets-install.sh` first: it writes a missing file from the store and names, without
  touching, a local file that differs (exit 3, the start goes on).
- After changing a value in `secrets-dev/`: `scripts/dev/secrets-put.sh <name>` (checks the copy decrypts to the same
  bytes), commit. To take the store's value over a local one: `scripts/dev/secrets-install.sh --replace`.
- `scripts/dev/secrets-check.sh` (no key needed, also in CI) checks names, encryption and recipients.
- Which of these values are in use, and how to replace one on the live site: `secrets.md`.
- Add or remove a machine key: edit `.sops.yaml`, `scripts/dev/secrets-rekey.sh`, commit; after removing one, rotate.

**Restore drill (zxstation lost):** on the laptop, with its age key in `~/.config/sops/age/keys.txt` (the owner's
backup), clone the repository and run `scripts/dev/secrets-install.sh` (writes `secrets-dev/`), then `mvp-up.sh`. Checked
2026-11-29 on zxstation into a scratch folder: 10 files byte-identical with the same modes, a second run changed nothing.

**Second copy of the master key (need N2, `_docs/OPERATOR_TODO.md`):** independent of git and of age keys, the owner
keeps `secrets-dev/master_key` (base64) in a password manager and on paper. Without the key every stored file is
unreadable (`environment_strategy.md`, master-key backup rule). Since 2026-12-02 the live site runs on rig with its own
key; the owner confirmed a second copy of that one on 2026-12-03 (`rig_runbook.md`).
