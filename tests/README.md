# Black-box test harness (AZ-3742; the system under test joined with E-31)

Design: `_docs/02_document/tests/environment.md`. This directory holds the shared entry command, the test compose file, the
Python consumer with its CSV reporter, and the `e2e-ctl` stub. Pipeline tasks and the E-31 scenarios plug into it.

## Run

    tests/run.sh --profile core            # start db + consumer, run the self-tests, tear everything down
    tests/run.sh --profile core --keep     # same, but leave the stack up
    tests/run.sh --profile h2              # the core stack with the worker-suite timings (harness H2)
    tests/run.sh --profile web             # the core stack plus the browsers container: the web app's Playwright suites
    tests/run.sh --profile android-emu     # the core stack plus the Android app on a virtual phone (API 34; --image 30 or 33)
    tests/run.sh reset                     # restore the database and blob volumes to the golden snapshot (stack must be up)
    tests/run.sh down                      # tear down a kept stack
    SEED_FAIL=1 tests/run.sh --profile core   # adds one failing self-test; the run must exit non-zero
    tests/tools/check-reset.sh             # needs --keep: writes rows, resets, checks they are gone and the time

Needs on the host: Docker with Compose, `openssl`, `python3`. The `core` run takes about 30 s.

Profiles: `core`, `h2`, `web`, `desktop`, `android-emu`. `core`, `h2`, `web` and `android-emu` have services; `desktop`
exits 3 with "not available yet" (never a pass). An unknown name prints the usage and exits 2. `h2` is harness H2 of the worker
tests (`_docs/02_document/components/09_worker_supervisor/tests.md`): the `core` services with `tests/compose.h2.yml` merged
over them (job lease 6 s, claim poll 100 ms, status 1 s, decoder silence 1 s, cancel grace 500 ms, photo timeout 5 s, shutdown
grace 3 s). The profile of a kept stack is in `e2e-results/.stack-state`, so `reset`, `rerun` and `down` use its files.
`selftests/stack/test_worker_harness.py` checks under either profile that the api and the worker run with its timings.
`h2` also declares FD, the scripted fake decoder (`src/worker/fake-decoder`, image target `fake-decoder` of
`deploy/docker/worker.Dockerfile`; script and record formats in the crate's module doc), as services `fd-interactive` and
`fd-general` (compose profile `fd`, never started by `up`). A suite takes a lane with `fdkit.FakeDecoderLane(ctl, lane)`:
`start(script)` writes `e2e-results/fd/<lane>/script.json`, removes the last `record.jsonl` and has e2e-ctl stop the real
decoder and start FD on its socket and scratch volumes; `record()` / `wait_for(kinds, seconds)` read what FD received
(a timeout adds FD's log); `stop()` puts the real decoder back. Both restart the supervisor unless `restart_worker=False`, so a case does not
wait out the reconnect backoff (1 s to 30 s); IT-09-15 itself passes `False`. FD is for fault and protocol cases only,
never for a media outcome.
`suites/worker/test_fake_decoder_stack.py` (AZ-4382 AC-3) runs under `h2` and is skipped under `core`.
Files over one 2 MiB block go through an upload session: `blockkit.upload(drive, parent_id, name, source)` (or
`jobkit.Media.commit_blocks`) streams a binary file object block by block, each with its BLAKE3, and commits the block
list; `blockkit.file_hash` is the server's file hash. `blockkit.ds25(dir)` writes DS-25 (1 GiB, dense, seeded, with an
MP4 head so the API types it a video) and its manifest once per results folder (`e2e-results/data/`; PT-09-3).
A perf case records what it measured with pytest's `record_property` (`h2cases.record_measured` adds the host line);
the report plugin keeps it in `metrics.json` under `measurements`, by test id (a passing test's printed output is
discarded).
`h2` also declares a second supervisor/decoder pair on the same queue (AZ-4391), compose profile `pair2`: `worker-b`,
`decoder-interactive-b` and `decoder-general-b`, built with `extends` from the first pair's services (same image,
hardening, limits and H2 timings) on their own socket and scratch volumes, and FD for its lanes (`fd-*-b`, lanes
`interactive-b` and `general-b` in `fdkit`). The stack never starts it: e2e-ctl `process-kill` op `up` of `worker-b`
(`StackCtl.second_pair`, the suite's `two_pairs` fixture) starts it and op `down` removes its containers.

### `android-emu`

The container `android-emulator` (target `android` of `tests/consumer/Dockerfile`) holds the emulator, adb and the
tests of `tests/consumer/android`. `run-in-container.sh` boots a fresh phone, adds the stack's root as a user certificate,
installs the release app and saves the snapshot `clean`. The fixture `phone` (adb) starts every test
from that snapshot, so a test cleans nothing up. The phone resolves `sunnycloud.test` and `idp.test`.

`phone.Phone` has what the app's tests need: photos seen by MediaStore, kills at seeded moments, memory, a packet capture.
Accounts, the test clock and bytes per route are the consumer's (`stackkit`, e2e-ctl `proxy-bytes`). Tests inside the app
process are the app's instrumented tests, started with `am instrument`.

Needs `/dev/kvm`, `ANDROID_HOME` with `emulator`, `platform-tools`, NDK and `system-images;android-<30|33|34>;google_apis;x86_64`,
Flutter, a JDK 17 to 21 in `JAVA_HOME`, and `cargo-about` on `PATH` (`scripts/ci/install-tools.sh cargo-about`, for the
app's third-party notices). The APKs are built first (`tests/tools/build-android-apks.sh`), with
the stack's address as `SC_SERVER_URL`; `app-release-http.apk` is the release app for a plain HTTP server, which it must refuse.
`tests/run.sh rerun android/test_app.py -k kills` repeats a part on a kept stack with the APKs already in
`e2e-results/android`; `E2E_ANDROID_IMAGE=30` chooses the phone there. `E2E_ANDROID_LIBRARY=50000` turns on the first
backup of a library with ten kills (`android/test_first_sync.py`, about 95 minutes, 30 GB of disk); start its stack with `E2E_RESET_BUDGET_SECONDS=300`,
because the reset afterwards deletes 11 GB and takes longer than the usual limit of 60 s. Log: `emulator.log` in that folder.

Exit codes: 0 all good, 1 a FAIL or a setup error, 2 usage, 3 profile not available yet.

## What `core` starts

| Piece | What |
|-------|------|
| `db` | `postgres:18-trixie` by digest, on `backend` only, role script `deploy/postgres/initdb.d/10-roles.sh` mounted read-only |
| `volumes-init` | one-shot: gives the blob volume to the api uid and opens the socket and scratch volumes to the api, worker and decoder uids |
| `migrate`, `keycheck` | one-shots of the api test image (`migrate`, `admin keycheck-init`), run before the golden snapshot is taken, so a reset restores a migrated, key-checked database |
| `mock-idp` | `tests/mocks/idp` as a container; `idp.test:9000` on `client-net` and `backend`; approves anyone, never published |
| `api`, `worker`, `decoder-interactive`, `decoder-general` | the SUT: the api test image (feature `test-clock`), the worker test image and the hardened decoder image with its seccomp profile, as in `deploy/compose/compose.dev.yml` |
| `caddy` | TLS 1.3 and HTTP/2 in front of the api (`sunnycloud.test` on `client-net`), with the release `deploy/compose/Caddyfile` (`TLS_ISSUER=internal`, AZ-4021); it is the TLS and secure-context provider of the stack, not a thing under test; its internal CA root is exported to `e2e-results/certs/root.pem`, which the consumer trusts |
| `consumer` | Python 3.13 image, on `client-net` and `ctl-net` only (no route to `backend`/`proxy`), read-only rootfs, no capabilities |
| `e2e-ctl` | host process (not a container) bound to the `ctl-net` gateway, started by `run.sh` |

Secrets (`postgres_password`, the two role URLs, the master key and the file that names it, the worker token, the share grant key, the mock identity provider's client secret, the ctl token) are generated per run into a temp directory and deleted at
teardown. Service and network names follow the canonical names (`proxy`, `backend`, service `worker`), not the
`worker-supervisor` / `proxy-net` / `backend-net` spelling of `environment.md`. The WAN shaper (needs `NET_ADMIN`; the timing tests run on the reference host), `mock-update-server` and the profiles
other than `core`, `h2` and `web` are not declared yet.

`E2E_KEEP_ON_FAILURE=1 tests/run.sh --profile core` leaves the stack up when the run fails, so the container logs can be read; remove it with `tests/run.sh down`. The first run builds the api, worker and decoder images (the decoder builds ffmpeg and libheif from source) and takes a long time; later runs use the layer cache.

## The web suites (profile `web`, AZ-3950)

`tests/run.sh --profile web` starts the `core` services (the api image serves the web bundle behind the release
Caddyfile, `sunnycloud.test`) and, instead of the consumer's pytest run, the `browsers` container: Playwright's own image
(`mcr.microsoft.com/playwright:v1.65.0-noble` by digest, the version of `@playwright/test` in `src/web/package.json`),
on `client-net` and `ctl-net` like the consumer, read-only rootfs, no capabilities, as the host uid. It runs the Playwright
project of the web app, `src/web/playwright.config.ts` and `src/web/tests/e2e/` (mounted read-only), in Chromium and
Firefox; WebKit runs only the cases tagged `@webkit` (Playwright WebKit is not Safari). Then the Safari runner
`src/web/tests/e2e/safari/run-safari.mjs` appends its rows: through `safaridriver` on the owner Mac, `NOT-RUN(HW-DEVICE)`
anywhere else, never PASS (its result mapping has a unit test in the web unit run). `E2E_PLAYWRIGHT_ARGS` narrows a run
(`"--project=chromium harness.spec.ts"`); on a kept `web` stack `tests/run.sh rerun <playwright arguments>` runs it again.
Rows go to the same `report.csv`, `not-run.csv` and `metrics.json` (heap series under `measurements`); a global setup
or teardown error is a FAIL row; a heartbeat line every 30 s, STALLED and an interrupted run after 2 minutes without a step.

- **Trust.** No engine runs with `ignoreHTTPSErrors`. The runner trusts Caddy's root by `NODE_EXTRA_CA_CERTS`, Firefox
  by an enterprise policy that installs the root (`PLAYWRIGHT_FIREFOX_POLICIES_JSON`), WebKit by the root mounted as the
  only system bundle. Chromium has no file trust store on Linux: `--ignore-certificate-errors-spki-list` with the key
  of Caddy's intermediate CA (`run.sh` exports it to `e2e-results/certs/intermediate.pem`) ignores any certificate error (issuer, name, expiry) for a chain that holds that key, so
  Chromium itself checks neither the issuer nor the host name. The global setup's Node TLS check (Caddy's root only,
  TLS 1.3) verifies the chain and the host name `sunnycloud.test` once per run.
- **Accounts.** The global setup restores the golden snapshot and makes the first admin with the setup token. Each test
  gets an invite of that admin (`exec-operator admin invite --admin <id> create`) and a fresh identity of the mock
  provider (`login_hint`, added to the provider's authorize address by a route during the sign-in only); Playwright's
  fresh context per test; at the end the operator's `admin user delete <id> --yes` (the existing `exec-operator`
  action, not the account's own route) and the test's download folder deleted. The global teardown waits until the
  operator's list holds only the admin.
- **Faults** (`harness/faults.ts`): Playwright routes on one API path of the page, so no proxy container: `answer`
  (status, headers such as `Retry-After` or `X-Request-Id`, problem body; the request never reaches the server) and
  `dropAfterSend` (decision D18: the request is re-sent by Playwright's Node client, `route.fetch`, with the method, URL,
  headers and body the browser gave the route and the context's cookies; the answer is read, then the browser's
  connection reset, so the server handles a copy of the page's request, not the browser's own bytes). Every other request goes to the server untouched. Faults below HTTP are the WAN shaper's.
- **Logs** (`harness/collectors.ts`): the network log of the context, `securitypolicyviolation` events and console lines
  naming the policy, a DOM observer for frames and media, page errors; in Chromium the headers its network service
  really sent (CDP), because Playwright's view of a request made under a route lacks `Sec-Fetch-*` and `Cookie`.
- **Heap** (`harness/heap.ts`): Chromium CDP `Performance.getMetrics` `JSHeapUsedSize`; Firefox's memory report
  (SIGRTMIN to its parent process, `explicit/` of windows, workers and `js-non-window`; SIGRTMIN + 1 collects first);
  Safari `vmmap` footprint in the Safari runner, labelled weak. Probe pages (`tests/e2e/probes/`) are served by the test
  under `/__e2e/probe/` with the policy Caddy sent for `/`; they are not in the bundle.
- **Cases.** `harness.spec.ts` (AZ-3950 AC-1, 2, 3, 5, 6), `web-session.spec.ts` (IT-16-9 browser half, IT-16-13 page
  half, AC-10 reload of AZ-3935), `web-errors.spec.ts` (IT-16-14, FT-P-79 steps 3 to 5; the database outage case is
  group X and restarts the database in a `finally`), `design.spec.ts` and `design-shell.spec.ts` (AZ-3956 AC-2, 3, 4, 6, 7,
  8: themes, fonts, no inline style or script per route, focus and dialog states, the shell per width, the notice
  banners; every case fails on a CSP violation; AC-6 (e) is group X: it restores the golden snapshot and makes the
  first admin again). After the suites, `run.sh --profile web` stops Caddy, runs the smoke case once more and expects
  exit non-zero with a FAIL row (its own report in `e2e-results/web/no-server/`), starts Caddy again and adds one
  row `tests/run.sh::AC-1 the smoke run fails with Caddy stopped` to the main report; that row's FAIL fails the run.

## Reports (`e2e-results/`, gitignored)

- `report.csv`: `Test ID, Test Name, Execution Time (ms), Result, Error Message`; Result is PASS, FAIL or SKIP. Collection
  and setup errors are FAIL rows.
- `not-run.csv`: `Test ID, Code, Reason` for every NOT-RUN test.
- `metrics.json`: counts, duration, versions, reference-hardware ids (empty in the skeleton).
- `ctl-audit.log`: one JSON line per `e2e-ctl` call (refused calls too); `e2e-ctl.log`: the stub's own output.
- The end-of-run summary prints `PASS=n FAIL=n NOT-RUN=n` and one `NOT-RUN(<code>): n` line per code. Any FAIL makes the
  run exit non-zero.

The consumer always runs `pytest -v --tb=short -p e2e_report`, verbose. Never add quiet flags.

## Removed tests (owner decision 2026-12-02)

The owner wants tests of our own core logic only, not of the infrastructure around it. Removed: the Docker edge suite
(`suites/edge`, tests of Caddy, TLS and the proxy) and the stack self-tests `test_sut_edge.py` and `test_isolation.py`
(Docker network checks), the Docker doctor suite (`suites/doctor`, `compose.doctor.yml`, `doctor-proxy/`, the
`doctor-*` api variants), the five NOT-RUN(HW-REF) perf cases of `suites/worker` and `suites/operator_cli`, `transfer-perf.spec.ts`
and the `perf`, `lan` and `gpu` profile names. The stack stays because the kept suites need it. The one security property
that only Caddy delivered, the web app's `Content-Security-Policy`, is asserted in the web Playwright suite
(`src/web/tests/e2e/web-session.spec.ts`, equal to `deploy/compose/csp.txt`, which the `browsers` service mounts).

## NOT-RUN rule

A test that cannot run is never PASS:

    @pytest.mark.not_run("NO-SERVICE", "the api service is not part of the core profile yet")
    def test_something(): ...

or `e2e_report.skip_not_run(code, reason)` inside a test. Both give SKIP with the message `NOT-RUN(<code>): <reason>`. A
plain `skip` is counted separately in the summary and `metrics.json` (`skip_without_not_run_code`).

Codes: the hardware classes of `environment.md` (`HW-REF`, `HW-DEVICE`, `H-WIN`, ...) plus **`NO-SERVICE`**, "the service this
test needs is not part of the profile / build yet".

> **Open item for the test owner (E-31):** `environment.md` defines no code for "service not available in this build yet".
> `NO-SERVICE` is the skeleton's choice; confirm it or name another, then update `environment.md`.

## Self-tests (`tests/consumer/selftests`)

- `unit/`: the reporter on synthetic pass, fail, skip, setup error, collection error and the NOT-RUN marker (no stack needed;
  on a host run `PYTHONPATH=tests/consumer pytest -v --tb=short -p e2e_report tests/consumer/selftests/unit` with
  `E2E_RESULTS_DIR` set).
- `stack/`: every `e2e-ctl` action answers a typed error with one audit line each (`bad_request` for the implemented
  ones given an empty body, `not_implemented` for the rest); no token is refused and audited.
- `test_not_run_sentinel.py`: one test marked `NOT-RUN(NO-SERVICE)`; it proves the NOT-RUN rule on every run.
- `test_seeded_failure.py`: collected only with `SEED_FAIL=1`.
- `tools/e2e-ctl/test_e2e_ctl.py` and `test_ctl_actions.py`: ctl unit tests, run by `run.sh` on the host (`python3 -m unittest -v` in that directory).

## Suites (`tests/consumer/suites`)

Test cases of the component test specs, run against the stack. `suites/http_api/`: IT-11-9 (listener placement on the test
image, AZ-3835 AC-2) and IT-11-17 (readiness through a database outage and a pending migration, AC-3). They reach the
listeners Caddy does not route (`:8081`, `:9090`, `:9091`) through the ctl action `internal-http` (`stackkit.py`).
The release-image leg of IT-11-9 is not run: the stack carries the test image only (see the leftover of AZ-3835).

`suites/media/` (AZ-3661, flow F10): `test_media_pipeline.py` commits a JPEG with EXIF orientation 6, three clips (above the
bitrate limit, compliant with the index first, compliant with the index last), a truncated HEIC and an SVG named `.png`, and
reads what the real supervisor and decoders made of them through the thumbnail, transcode and thumbnail-states routes and
`doctor`. `test_worker_crash.py` (AC-71) freezes both decoders (`process-kill pause`), kills the supervisor while a job is
in a decoder, starts it again, moves the test clock past the 10 s lease and counts what is left: one row per derived kind,
no unreferenced blob after the derived janitor, empty scratch volumes. NOT-RUN: a hostile-class decoder exit (needs the
decoder test image), and the supervisor kill during the input fetch and during the output post (no hold on those phases).
The files come from `tests/tools/gen_media.py`, which `run.sh` runs with the host's `ffmpeg` into `e2e-results/media`.
`test_at_08_1_bulk_priority.py` (AZ-3848, AT-08-1): a 500-photo bulk import by alice, then interactive photos by bob
(an account past 200 queued jobs gets bulk priority for every new job, IT-08-3); each of bob's photos is ready before
any bulk job created before it is claimed, judged from repeated `db-probe job_queue_rows` reads
(`<content hash>:<priority>:<status>` per job), and each small thumbnail is a 320 px WebP with its sides swapped for
orientations 6 and 8.
`suites/operator_cli/` (AZ-3815): AT-12-1 (`doctor --pre-flight` prints the provider's redirect URI, the first admin,
`doctor` exit 0), ST-12-1 (each one-time token once on its creating stdout, never in a stderr, a SUT log, an audit row or
host `ps`; the master key nowhere), ST-12-2 (`admin user delete`, `rewrap`, `epoch-bump`, `migrate revert` without `--yes`
exit 3 and change no row, migration or epoch), ST-12-3 (`doctor` and `scrub run --full` open no listening socket in the
api's network namespace) and ST-12-4 (the api role is refused `DROP TABLE` and `CREATE TABLE`, the api holds no migrator
secret). `test_restore_drill.py` is AT-12-2: a dump, an epoch bump, the dump loaded under a stopped api, `serve` refusing
with the bump named, `doctor` failing on the epoch, the bump, `scrub run --full`, `doctor`, ready, and a device cursor of
before the dump told to resync. PT-12-1 and PT-12-2 run on a fresh install whose api has its janitors at their product
default intervals (e2e-ctl `api-variant` `production-intervals`, set back to `default` afterwards; fixture
`production_intervals`), with the accounts made by invite through the product's routes (`perfdata.py`). PT-12-1: DS-29
(500 accounts) and DS-11 (100,000 files), then `serve` killed and started to its first `/readyz` 200, `admin user list`,
`doctor`, `doctor --json`, `scrub status` and `admin media-stats`, each timed by e2e-ctl around `docker compose exec`,
and the api container's cgroup memory peak through `doctor` (`inspect {"usage": "api"}`). PT-12-2: 20 accounts, then 10
idle minutes: the api container's CPU share (cgroup `cpu.stat`) and every janitor's cycles on its production interval
(`/metrics`). Both record each metric with its target, failure threshold and verdict in metrics.json `measurements`; the
bounds are not asserted: their NOT-RUN(HW-REF) cases were removed (see "Removed tests").

`suites/quota/` (AZ-3772): AT-07a-1 sets alice's limit to 200 GiB with the operator CLI, opens 100 upload sessions of
50 GiB each, and checks that only as many as the quota allows (or the session cap the api runs with, `inspect
{"settings": "api"}`) are accepted, the rest refused 507 `quota_exceeded`, the accepted ones reserved and nothing reserved
after they are aborted. Each accepted session preallocates its blob file, so the case needs about 210 GiB free on the
blob volume (above the free-space floor `doctor --pre-flight` reports) and is NOT-RUN(C-LARGE) on a smaller one.
AT-07a-2 uploads 20 photos and two clips through the real worker and decoders and checks that alice's `used` is the sum
of the originals after the uploads and again after every thumbnail, preview and transcode is made; then e2e-ctl
`quota-drift` adds 777 bytes to her stored usage and `doctor --json` must report that drift for her account, where it
reported none before.
`tests/run.sh rerun <pytest args>` runs the consumer against a kept stack without starting or stopping it; a change in
`tests/tools/e2e-ctl/` needs a new stack (the ctl process is started once).

## The sync core's real-server suite (`tests/tools/sync-core-suite.sh`, AZ-3971)

The Rust client `HttpSyncClient` against this stack: the `#[ignore]` cases of `src/sync-core/tests/real_stack/`
(IT-13-3, 5, 6, 7, 12, 14, 16, 18 and ST-13-2 of `_docs/02_document/components/13_sync_core/tests.md`). Start a stack
with `tests/run.sh --profile core --keep`, then run `tests/tools/sync-core-suite.sh [case...]`; `tests/run.sh down` after.
The driver builds the test binary (`SYNC_SUITE_TARGET_DIR`, default `src/target`) and runs each case in its own process
in a throwaway container of the consumer image on `client-net` and `ctl-net` (label `sunnycloud-suite=sync-core`,
removed at the end), with Caddy's root and the ctl token mounted. Each case restores the golden snapshot, makes its
account by invite through mock-idp and its device tokens by the RFC 8628 grant, and writes its row to
`e2e-results/sync-core/report.csv` (`not-run.csv`, `measurements.jsonl`, `<case>.log`, `<case>-proxy.jsonl` and
`<case>.out` next to it). A run without case names starts a new report; named cases add their rows to it. DS-09
(5 GiB) is written by the case `prepare_ds_09` to `e2e-results/data/sync-core/` (a named `large::` case without it gets
it first) and deleted at the end unless `SYNC_SUITE_KEEP_DATA=1`. ST-13-2 runs last, because it checks every other
case's token scan. The legs that need the WAN shaper or the `C-LARGE` runner are NOT-RUN rows.

## e2e-ctl

`tests/tools/e2e-ctl/e2e_ctl.py`, Python stdlib only. `POST /v1/actions/<name>` with `Authorization: Bearer <token>` and a
JSON body of parameters. Implemented (`ctl_actions.py`, with `ctl_worker.py`, `ctl_security.py` and `ctl_operator.py` mixed in): `internal-http` (one HTTP request to a listener of the api on the
backend network, or to the worker's ops port `:9090` with `service: "worker"`; `lines_with` keeps only the lines of
the answer holding a text, read whole first, as for a metrics page; `auth: "worker"` adds the worker bearer on
the api's listeners only, and it never leaves ctl), `db-outage` (`op` `stop` or `start`,
start waits for a healthy database), `interrupted-upgrade` (`op` `revert` with `steps`, or `apply`, through the product's
own `migrate`), `process-kill` (`kill` or `start` of the api, the worker or a decoder, whose runner is the container's main process;
`pause` or `unpause` of a decoder; `fake` or `real` of a decoder (h2: FD in its place, or the decoder back); `stop` of the worker (SIGTERM, then its exit code and how long it took); `restart` of the api, waiting for it to be healthy, with `worker_token: "next"` (a second
accepted token in `worker_api_token_next`) or `"drop-old"` (the next or a fresh token becomes the only one: a worker still
holding the old one gets 403 until it restarts; the old token is kept in ctl's own `worker_api_token_retired` for the
secret scan); the secret files are rewritten in place and no token is returned),
`inspect` (a container's state, start time and restart count, its log tail, a decoder's processes listed by `docker top`,
the timing and limit settings the api or the worker was started with (`SUNNYCLOUD_MAX_OPEN_SESSIONS`,
`SUNNYCLOUD_BLOB_PREALLOCATE`; `null` when unset), the top-level names in a decoder scratch volume, a secret
scan that returns only counts (the given tokens, the master key and the run's worker tokens, retired ones included), a
database login tried for each role from the worker's network namespace (`db_login`), the api role's DDL rights and
whether it holds a migrator secret, or a supervisor's `usage`: the peak RSS (`VmHWM`), RSS and CPU seconds of the
`worker` or `worker-b` process, read on the host's `/proc`; `{"usage": "api"}`: the api container's cgroup v2
`memory.peak`, `memory.current` and `cpu.stat` `usage_usec`, read on the host under `/sys/fs/cgroup` for the cgroup of
its first process, so every process of the container counts and a container start begins a new peak), `db-probe` (fixed
queries, among them the media jobs and derived rows), `db-restore` (the golden snapshot, or a named `pg_dump` and its
load), `exec-operator` (an operator command in the api container, in a one-off api container while `serve` is down, or
`migrate ...` in a one-off `migrate` container; the answer has the exit code, the last 4,096 characters of stdout and
stderr, `stdout_lines` (counted before that cut) and `elapsed_ms` (timed by ctl around the `docker compose` command);
optionally sampling the api's listening sockets while it runs), `scratch-fill` (leftover job trees in a decoder scratch volume), and the worker suite's input faults in `ctl_worker.py`: `bit-flip` (one bit of a blob's first chunk), `job-row-edit` (one bit of a queued job's `content_hash`) `worker-variant` (the worker recreated with a file of `tests/h2-variants/`, or as the stack defines it: `photo-limit-1mib`, `small-scratch-general`, `silence-default`) and `cpu-limit` (a decoder's CPU quota, with the one it had in the answer).
In `ctl_operator.py`: `api-variant` (the api recreated with a file of `tests/api-variants/`, then healthy, or as the
stack defines it with `default`: `production-intervals` puts the janitor intervals the stack shortens back at their
product defaults, for PT-12-1 and PT-12-2; `github-oidc` and `version-gate` serve the sign-in and version-gate cases) and `quota-drift` (one fixed update that adds 777 to an account's stored
`used_bytes`, the id parsed as a UUID; `edited` 0 when the account has no quota row). `inspect` also lists a container's environment names, secrets, mounts, volumes, networks, capabilities, Docker socket and media tools, and filters a log to the lines holding a text (`lines_with`). The audit line names the action and status, never the body.
Typed JSON errors `{"error": {"code", "message", "action"}}`: `not_implemented` (501) for every other action in `actions.json`,
`unauthorized` (401) without or with a wrong token, `unknown_action` / `not_found` (404), `method_not_allowed` (405). The
audit line is written before the response. A wildcard bind address is refused.

`actions.json` lists the 28 rows of the Fault injectors table in kebab-case. `environment.md` names four of them itself
(`inspect`, `internal-http`, `alternate-key`, `exec-operator`); the other names are derived from the row titles. The real
names are an open item for E-31. The "account purge" teardown action named in the Isolation section is not a row of that
table and is not listed.

## reset

After the database is healthy, `run.sh` stops it, copies the `pgdata` and the `blobs` volumes to two more volumes (the
golden snapshot) and starts it again. `reset` stops api, worker and database, does the reverse copies and starts them. The
blob volume goes back with the database because the api refuses a database whose epoch is below the blob volume's `.epoch`
marker (a restore without `admin epoch-bump`). The XFS blob-volume snapshot of the reference host is E-31's and is not covered.
