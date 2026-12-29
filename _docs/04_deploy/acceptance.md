# Acceptance stack: the whole product path without a real Google sign-in

A second, isolated copy of the MVP stack plus a mock OpenID Connect provider, a one-origin web server and a Playwright
smoke test. It proves the path browser, SPA, API, worker, decoder and Postgres end to end. It never touches the live MVP
stack (`mvp_runbook.md`).

## Run

```bash
export PATH="$HOME/.bun/bin:$PATH"                          # Bun 1.5.0
scripts/dev/acceptance-up.sh                                # build (own target), database, mock IdP, api, worker, 2 decoders, office, web server
scripts/dev/acceptance-status.sh                            # units, container, five health URLs, listeners; exit 1 when anything is down
scripts/dev/acceptance-curl-check.sh                        # sign-in proof without a browser: setup token, then an invite for bob, then the WebSocket upgrade
scripts/dev/acceptance-down.sh && scripts/dev/acceptance-up.sh   # the setup token works once per database, so the next run starts fresh
(cd tests/e2e && bun install && bun run test)               # Playwright smoke (E2E_SHOTS=<dir> keeps the screenshots)
scripts/dev/acceptance-down.sh                              # removes everything below
scripts/dev/acceptance-cli.sh admin setup-token             # the server CLI against this stack
```

People have a limit of 10 GiB here; `ACC_DEFAULT_QUOTA=` (set, empty) leaves the limit out, so they share the free space (AZ-4733).
A second stack beside a running one needs its own `ACC_NAME`, `ACC_DATA`, `ACC_TARGET` and `ACC_PORT_BASE`.
`ACC_SKIP_BUILD=1` reuses the binaries and the web bundle of the last start. A cold build is about a minute; progress is printed every 30 s.
Playwright is pinned at 1.65.0, whose Chromium revision 1254 is the one in `~/.cache/ms-playwright`; on another host run `bunx playwright install chromium` once.

## What is separate from the live stack

| | Live MVP | Acceptance |
|---|---|---|
| Origin | `https://drive.zxsanny.com` (Caddy 80/443) | `http://localhost:18800` (Bun web server), or `https://<ACC_HOST>:18800` |
| Loopback ports | 8080, 8081, 9091, 9092, 5532 | 18800 to 18806 (`ACC_PORT_BASE`; start refuses a taken port) |
| systemd --user units | `sunnycloud-mvp-*` | `sunnycloud-acc-{api,worker,decoder-interactive,decoder-general,office,idp,web}` |
| Database | Postgres container, volume `pgdata`, database `sunnycloud` | container `sunnycloud-acc-db`, database `acceptance`, data on tmpfs |
| Data, secrets, logs | `sunnycloud-data/`, `secrets-dev/` | `/develop/zxsanny/sunnycloud-acceptance/` (`ACC_DATA`, must end in `sunnycloud-acceptance`) |
| Binaries | `/develop/zxsanny/targets/stack` | `/develop/zxsanny/targets/acceptance` (cargo target and a copy of `src/web` with its bundle; a build cache that `down` keeps, `ACC_PURGE_BUILD=1` removes) |
| Cookies | host `drive.zxsanny.com` | host `localhost` (cookies ignore ports, but a fresh Playwright context has none) |

Everything listens on 127.0.0.1 only (the mock IdP has no setting to change that), unless the stack is opened by a LAN address (next section). `acceptance-down.sh` leaves no unit,
container, database or data directory. The scripts source `mvp-lib.sh` and override only the unit name, the data directory and the target.

Why a throwaway database container and not a second database in the MVP Postgres: roles are cluster-wide (the schema
owner and revokes of `10-roles.sh` would be shared with the live database), a test run would compete with the live
server for connections and disk, and dropping it must leave nothing behind. The container uses the MVP's pinned image and the same `10-roles.sh`.

## Why `development`

The server refuses plain http in three places, so the acceptance settings are `environment=development` and `allow_plain_http_dev=true`:

1. `components/01_identity/src/config.rs` `check_public_url`: `allow_plain_http_dev` is `ForbiddenInRelease` when `environment=production` (AZ-4423), so a production server never takes an `http://` `public_url`; the former `shared/config` rule of the same name was removed in AZ-4419.
2. `components/01_identity/src/config.rs` `check_public_url`: an `http://` `public_url` also needs `allow_plain_http_dev`.
3. `components/01_identity/src/outbound/destination.rs` `url_refused`: the provider client refuses an `http` issuer unless `allow_plain_http_dev`. Loopback is not refused (only link-local and metadata addresses are).

`development` also lifts the lower bound of duration settings; the stack sets no short duration. Cookies stay `__Host-` and `Secure`: Chromium
treats `http://localhost` as secure, and the test asserts that the session cookie is kept (`secure`, `HttpOnly`, `SameSite=Lax`).

## Pieces

- `tests/mocks/idp/`: the mock IdP (Bun, no framework, no runtime dependency). Discovery, `/authorize` (auto-approves the configured user, PKCE S256 and `state` required, exact redirect URIs), `/token` (RS256 id token with `iss aud sub email email_verified name nonce iat exp`, key generated at start, one-use codes), `/jwks`. Users `alice` (the default) and `bob`; `POST /__control/user {"user":"bob"}` switches the default. `cd tests/mocks/idp && bun test`.
- `tests/e2e/server/web-server.ts`: one origin for the SPA and the API (standing in for Caddy): the SPA with the release policy of 16 §5 (read from `deploy/compose/csp.txt`, the one source the release and MVP Caddyfiles are checked against), `/api/*` proxied with streaming and the original `Host`, and the WebSocket upgrade of `/api/v1/realtime`. A refused upstream handshake is a 502 here, not the API's status.
- `tests/e2e/tests/smoke.spec.ts`: the Playwright test (serial). Media files are generated at test time (JPEG and HEIC of 3000 px, PNG, WebP, MP4, MOV, a 40 MiB random file, a text file with a markup file name).

## What the smoke test proves

First-run setup page with the setup token, sign-in through the mock IdP, a folder, uploads through the real file input (small and large paths), then after a reload: every image and video row loads a real thumbnail (at most 320 px wide), no `<video>` element exists, the lightbox opens a 1440 px WebP preview of an image and the poster (`size=small`) of a video, downloads of three files match their source SHA-256, a markup file name is text, and the whole run has no CSP violation, page error or console error. Thumbnails come from the real worker and decoder; the test reloads (bounded, 150 s) because the web client has no realtime push yet.

## What it does not prove

- Real Google (consent screen, `accounts.google.com` discovery, key rotation, the client's redirect URI registration).
- Cloudflare, Let's Encrypt and Caddy (TLS, the h2c upstream, HTTP-01, the real WebSocket path through the proxy); this stack uses a Bun proxy over http.
- Safari and iOS (and Firefox): Chromium only.
- Realtime behind Caddy and Cloudflare (the proxy here is Bun); the live tests prove the browser client against the API.
- Production-mode validation (`environment=production`, https `public_url`), the container decoder stage, a 1 GB video, the transcode path (its jobs end `dead` with `Unsupported`), more than two sessions at once.

## Opening the stack by the host's LAN address

`ACC_HOST=192.168.88.100 scripts/dev/acceptance-up.sh` serves the web port on that address only, over https with a throwaway self-signed certificate for it (`$ACC_DATA/tls/`, 30 days, remade when the address changes). Origin becomes `https://192.168.88.100:18800`; the API, the worker and the mock IdP stay on 127.0.0.1, so a sign-in works from this host only. The host is written to `acceptance.env`, so `status`, `api-ctl`, `down` and the Playwright config use the same origin; `acceptance-down.sh` removes it with the rest, so every `up` that should use the address names it again. Playwright then sets `ignoreHTTPSErrors`. Why https and not plain http on the address: Chromium keeps a `Secure` or `__Host-` cookie only from https or localhost, and its `--unsafely-treat-insecure-origin-as-secure` flag does not change that (the sign-in cookie was dropped and the callback answered `invalid_request`).

## Decoders under systemd are isolated like the container

The worker refuses a decoder whose self-check fails (10 section 4). A plain user unit has the user's whole rights, so `start_process` in `mvp-lib.sh` starts the decoder units (MVP and acceptance) with `NoNewPrivileges=yes`, an empty `CapabilityBoundingSet`, `PrivateNetwork=yes` (the socket is a file path, so the worker still reaches it), `ReadOnlyPaths=/` with only the run directory and the scratch root writable, and `env -i` with the decoder's own keys. Without them the worker stays unready and `acceptance-up.sh` stops at "worker ops did not answer 200".

## Without the sandbox, where the host refuses it (rig)

Ubuntu's AppArmor refuses the namespaces that the units' sandbox needs, and every unit then ends with `226/NAMESPACE` and an empty
log. `acceptance-up.sh` tries one sandboxed unit first and stops with that reason. `ACC_NO_SANDBOX=1` (owner, 2026-12-25 and 2026-12-29)
starts the api and the worker without it:

```bash
export DOCKER_HOST=unix:///run/user/1000/docker.sock      # on rig: else the database lands on the live site's engine
ACC_NO_SANDBOX=1 ACC_SKIP_BUILD=1 scripts/dev/acceptance-up.sh      # no release build on rig: use binaries built before
```

- **What is lost:** the api and the worker have the rights of the login user, so they can read the home folder and other projects. Use it
  with your own test files only.
- **What stays on:** no new privileges, the system call filter, the address families, no memory that is both writable and executable.
- **What does not run:** the decoders and the Office process, which open files of other people. So there are no previews and no Office
  editing, and the worker never becomes ready; `acceptance-status.sh` says so and does not count it.
- It is refused together with `ACC_HOST`. It is written to `acceptance.env`, so `status`, `api-ctl` and `down` need no setting. The live
  stack (`mvp-*.sh`) has no such setting.

## Edge cases and concurrency (also in the smoke test)

- A 0-byte file, a 255-character name, a Ukrainian and emoji name, a text file named `.jpg` and two files with the same name all upload. The empty, long, Unicode and fake-JPEG files end as rows with a "No preview" icon; the Unicode file downloads under its own name with the same bytes.
- Two files with the same name in one folder are both kept: the second is listed as `same-name (conflict copy <date time> web).txt`.
- Two browser contexts of the same user upload a fresh 40 MiB file at once; both transfers finish, both files are listed and a download matches the source hash.
- The page ignores a file pick made before the folder has loaded (no message). The test waits for the loaded folder first.

## Live behaviour (`tests/e2e/tests/web-live.spec.ts`, runs after `smoke.spec.ts`)

Context A and context B are two browser contexts of alice (B carries A's session). B opens the same folder and only watches.
1. A uploads a JPEG, a HEIC and an MP4: the rows appear in B and each thumbnail turns into a loaded image, with no reload (a marker survives) and no request from B other than loading the ready thumbnail images (no listing, `thumbnail-states` or `changes`); no console error.
2. A deletes a file in the UI and moves another out of the folder with `PATCH /nodes/{id}` (the web UI has no move yet): both rows leave B.
3. `acceptance-api-ctl.sh stop`: B's chip says Reconnecting; `start`: it returns to Live by itself, and a file uploaded in A after the restart appears in B once, with no duplicate rows.
4. B idle for 70 s: no REST request at all, the chip never leaves Live, two Pings and two Pongs cross the socket.
5. A third context signs in as alice; A deletes that session with `DELETE /sessions/{id}`; that page goes to `/login` (close 4401).

## Session renewal, device approval, account and admin (`web-renewal`, `web-device`, `web-account-admin`)

- `web-renewal.spec.ts`: a sign-in sets `__Secure-refresh` (HttpOnly, Secure, SameSite=Strict, path `/api/v1/auth/session-renewals`). With only the session cookie deleted (the state of an expired 15-minute cookie) a reload stays signed in, sets a new session cookie and rotates the refresh cookie. With both deleted a reload shows the sign-in page.
- `web-device.spec.ts`: the desktop app is played by `POST /device-grants` on the API port with `X-Forwarded-For` (trusted from 127.0.0.1). Same place: no warning, Approve connects the device, the poll gets its token, the account lists it. Another place: warning, Deny is the main button, Approve needs the tick, Deny yields no token. A used or unknown code ends on one "expired or isn't valid" page. Signed out: sign-in first. Not run: AC-5 (10-minute expiry, no test clock) and AC-7 (six wrong codes would block the page for the other specs).
- `web-account-admin.spec.ts`: profile, storage and the current-browser chip; a second browser of alice is listed and "Revoke browser" signs it out; the admin tabs, an invite created with a note and revoked, the health table; bob (a member) gets "Page not found" and 403 from the admin API. Not run: account deletion and provider linking.

Run the whole suite on a fresh stack each time (`acceptance-down.sh && acceptance-up.sh`); the setup test needs an empty database.
