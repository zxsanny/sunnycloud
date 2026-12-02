# Proposal: remove the infrastructure tests (owner decision of 2026-12-02)

Status: APPROVED by the owner on 2026-12-02 and executed in AZ-4457 (answers and results: last section, "Decisions and status").
The text below is the proposal as it was written, before the answers. It needed the owner's answers to the questions in "Borderline items" and the
approval of the waivers in "AC waiver table" (the repo rule in `quality-thresholds.md`: AC/restriction scenario coverage
is 100% or an explicit waiver per uncovered item, with a reason).

Owner decision (quoted): "I don't need infra tests. I need business logic tests, not integration layer tests. We're
building a cloud engine, an alternative to Google cloud: test only our own core logic." Delete: infrastructure tests.
Keep: API behaviour tests, CLI behaviour tests (incl. real-Postgres component tests), media pipeline tests, web UI tests
(vitest and Playwright). Audit and lint gates stay CI gates.

How this was made: read-only. `git ls-files`, `grep`, reading test files, specs, task files and `ci.yml`. Nothing was
built or run, so every time and CI-minute figure is either taken from the last local report in `e2e-results/` (it holds
one run: the edge suite alone) or marked "estimate". CI logs were not read.

## Summary

- **Clear INFRA, proposed for deletion: 64 test cases, 9 deploy check scripts, 23 CI-script tests.** Of the 64 cases:
  24 edge-suite functions (32 cases) that test Caddy, TLS and the proxy; 6 stack self-tests of the harness network;
  33 decoder container cases that test Docker flags, seccomp, cgroups, GPU and perf; 1 Rust test that parses `api.Dockerfile`.
- **Not infra, stays:** all Rust workspace tests (about 4,800 test attributes), 158 consumer API/CLI/media/worker cases
  (minus 5 perf cases), 28 decoder media cases + 13 decoder runner-logic cases, the web vitest and Playwright suites,
  `tests/e2e` (MVP acceptance), the harness tools and their tests, all CI gates (audit, deny, clippy, fmt, pinning, licence,
  secret scan, migrations, coverage).
- **CI never runs `tests/run.sh`.** The Docker consumer suites and the web Playwright profile run only by hand, so deleting
  the edge suite saves no CI minutes (only local ones). The CI savings come from the `images` job, the `-test` image
  build legs, the CI-script tests and the decoder suite (see CI table).
- **Docker test stack stays.** The kept consumer suites, the web Playwright profile and the sync-core real-stack cases need:
  `db`, `migrate`/`keycheck`, `api` (test-clock image), `worker`, both decoders, `mock-idp`, `e2e-ctl`, the golden-snapshot
  reset, and Caddy as the TLS and secure-context provider (`https://sunnycloud.test`; Secure `__Host-` cookies need it).
  Only the tests OF Caddy go; Caddy itself stays in the stack. Removable from the stack: `compose.doctor.yml`,
  `tests/doctor-proxy/`, `tests/api-variants/doctor-*.yml` (with the doctor suite), the `perf`/`lan`/`gpu` profile names.
- **Product ACs left with no test: none by id.** Every AC keeps at least one test; waivers are needed for 8 restriction or
  scenario-step items (table below: RESTRICT-16, NFT-SEC-11 steps 1-2, FT-P-05 step 3, FT-P-69 step 3, IT-16-9 header half,
  NFT-SEC-50 step 5, AC-25 sandbox parts, NFT-SEC-36) and, if the perf tier goes, the numeric budgets of 26 PT cases.
- **Real security properties found behind "infra":** the web app CSP exists only in Caddy (`csp.txt`); the API does not send
  it. After deletion no test fails if it weakens (Risk R4, recommend one assertion in web Playwright). The decoder sandbox
  flags would be unverified (R6). Everything else (HSTS, nosniff, 404 for worker/ops paths, forged `X-Forwarded-For`,
  attachment sandbox) is already covered by Rust API tests (R1, R2, R3, R5).
- **Expected effect** (estimates unless stated): `tests/run.sh --profile core` loses at least 7.3 min (edge suite, measured
  439 s, of which 236 s is the 5 GiB case) plus the doctor suite (6 cases, each recreates the api, estimate 3-5 min). Other
  suites were not measured. CI: `images` job (15 min cap) shrinks to one step; `image-build` loses 2 of 5 legs (api-test
  and worker-test, about 4 min each per the CI comment); `supply-chain` loses the script-tests step; `decoder-suite` runs
  41 cases instead of 74.

**Decisions needed from the owner (details in "Borderline items"):**
1. Doctor consumer suite (6): delete? Recommended YES (the Rust component tests already prove the same findings).
2. Decoder container suite: delete 33 hardening/perf/GPU cases, keep 28 media + 13 runner-logic cases? Recommended YES.
3. Decoder sandbox smoke (`check-decoder-seccomp.sh` + the one `st_isolation` case): keep as the only sandbox check? Recommended KEEP.
4. Perf tier (26 Rust cases ignored as NOT-RUN(HW-REF), 3 decoder, 5 consumer, 1 web spec): delete? Recommended YES, with the PT waivers.
5. `pipelines-large` (4 cases, 1 GiB, 40 min job): keep, but off the PR gate? Recommended: keep the tests, run nightly or by hand.
6. sync-core real-stack cases (11, need the Docker stack): keep? Recommended KEEP (client logic against the real server).
7. CI-script tests: keep only `test-audit.sh` and `test-check-audit-sql.sh`? Recommended YES, delete the other 23.
8. Deploy-owned guards of security properties (CSP in Caddyfile, Dockerfile FROM digests, rig loopback-only exposure,
   secrets in build context): which to keep as cheap gates? Recommended: CSP assertion in web Playwright, FROM-digest check
   moved to `supply-chain`, the rest delete.
9. Spec files `performance-tests.md` and `resource-limit-tests.md`: delete or mark WAIVED? Recommended mark WAIVED (history stays).

## Inventory

Class: INFRA = proposed delete; LOGIC = keep; BORDERLINE = owner decides (recommendation given); PERF = perf/hardware tier,
folded into question 4. Counts are test functions or cases found by grep (not run). "Evidence" is the file's own docstring
or content.

### Consumer pytest (`tests/consumer`, black box through the Docker stack)

| Path | Kind | Count | Class | Evidence |
|------|------|-------|-------|----------|
| `suites/edge/test_edge_transport.py` | pytest vs Caddy | 4 fn (7 cases) | INFRA | "the release Caddyfile's transport at the edge": TLS 1.3, ALPN, old TLS refused, port 80 redirect; HSTS/nosniff x20 routes |
| `suites/edge/test_edge_listeners.py` | pytest vs Caddy | 5 fn (13 cases) | INFRA | "only the API's public listener is behind Caddy, the client cannot plant its own address"; Rust has `worker/listeners.rs`, `ops.rs`, `registry/spa.rs`, `middleware/client_ip.rs` |
| `suites/edge/test_edge_spa_csp.py` | pytest vs Caddy | 3 | INFRA (see R4) | the CSP is added by the Caddyfile (`deploy/compose/csp.txt`); no API code sends it |
| `suites/edge/test_edge_compression.py` | pytest vs Caddy | 5 | INFRA | "the release Caddyfile compresses the web app's files and never an /api answer" (AZ-4420) |
| `suites/edge/test_edge_attachment_headers.py` | pytest vs Caddy | 2 | INFRA (duplicate) | API's own sandbox CSP/attachment/nosniff; Rust `11_http_api/tests/it/content/headers.rs` asserts `content-security-policy: sandbox` and `attachment` |
| `suites/edge/test_edge_large_bodies.py` | pytest vs Caddy | 3 (1 NOT-RUN) | INFRA | "large bodies pass the release Caddyfile ... without a 413"; 5 GiB case = 236 s; the disk-growth case is NOT-RUN(NO-SERVICE) |
| `suites/edge/test_edge_realtime.py` | pytest vs Caddy | 1 | INFRA | "the realtime WebSocket works through the release Caddyfile" (Upgrade over HTTP/1.1 route); Rust `pipeline_realtime.rs` and `web-live.spec.ts` test the feature |
| `suites/edge/test_edge_framing.py` | pytest | 1 | INFRA | already `not_run("NO-SERVICE")`: needs a browser; never passed |
| `suites/edge/{edgekit,h2wire,conftest}.py` | helpers | 3 files | INFRA | used only by the edge suite (grep) |
| `suites/doctor/` + `tests/compose.doctor.yml`, `tests/doctor-proxy/Caddyfile`, `tests/api-variants/doctor-*.yml` (6) | pytest + fault proxy | 6 | BORDERLINE (rec: delete) | doctor `public_url`/`proxy` checks with a second Caddy as fault proxy; Rust `11_http_api/tests/it/doctor/mod.rs` runs the same 7 faults with real TLS handshakes and a real 3 MiB HTTP/2 probe; `AT-12-1` (doctor exits 0) stays in `operator_cli` |
| `suites/sign_in` | pytest API | 17 | LOGIC | sign-in limit per address, audit ids only, negative callbacks, session rules |
| `suites/first_run` | pytest API | 6 | LOGIC | fresh install, setup token, first admin (F1) |
| `suites/share_links` | pytest API | 5 | LOGIC | share link expiry, revocation, wrong-password limit (F11) |
| `suites/account_deletion` | pytest API | 4 | LOGIC | purge removes every row (F13) |
| `suites/quota` | pytest API | 2 | LOGIC | refusal leaves nothing reserved, derived data does not count |
| `suites/http_api` | pytest API | 11 | LOGIC | `/readyz` follows the real database (IT-11-17); route-to-listener placement (IT-11-9); version gate |
| `suites/operator_cli` (`test_operator_cli`, `test_restore_drill`) | pytest CLI | 8 | LOGIC | install check, secrets never leave the secret channel, destructive confirmation, api role cannot change schema, restore drill |
| `suites/operator_cli/test_pt_12_*` | pytest perf | 2 NOT-RUN | PERF | `not_run("HW-REF")`: command latencies, scheduler overhead |
| `suites/media` | pytest media | 16 | LOGIC | real supervisor and both real decoders: bulk priority, pipeline, worker crash |
| `suites/worker` (24 files) | pytest worker | 54 | LOGIC | supervisor behaviour with the fake decoder (leases, retry, hostile frames, shutdown) |
| `suites/worker/test_pt_09_*` | pytest perf | 3 NOT-RUN | PERF | `not_run("HW-REF")` |
| `selftests/stack/test_sut_edge.py` | harness self-test | 4 | INFRA | "the stack's front door": TLS 1.3, no backend names resolve |
| `selftests/stack/test_isolation.py` | harness self-test | 2 | INFRA | consumer cannot resolve or reach the database: Docker network isolation |
| `selftests/stack/test_ctl_stub.py`, `test_worker_harness.py` | harness self-test | 3 + 5 | LOGIC (harness) | ctl actions and worker-timing config used by the kept suites |
| `selftests/unit/*`, `selftests/test_*.py` | tests of the test kits | 44 + 2 | LOGIC (harness) | cheap, no Docker; stay while the kits stay |
| `tests/tools/e2e-ctl/test_*.py` (6 files, about 118 tests) | harness tool tests | about 118 | LOGIC (harness) | the fault injector the kept suites call |
| `tests/mocks/idp/test/provider.test.ts` | mock tests | 1 file | LOGIC (harness) | the mock identity provider the sign-in suites use |

### Rust, web, acceptance

| Path | Kind | Count | Class | Evidence |
|------|------|-------|-------|----------|
| `src/**` Rust unit and integration tests (workspace, real Postgres, real tools) | cargo | about 4,800 attributes | LOGIC | none needs Docker, Caddy, TLS, compose or systemd except the rows below |
| `src/server/tests/server_info_version.rs` (3rd test only) | cargo | 1 of 3 | INFRA | reads `deploy/docker/api.Dockerfile` and checks `ARG VERSION` order; the other two tests (reported version) stay |
| `src/server/tests/healthcheck_ops_addr.rs` | cargo | 4 | LOGIC | the `healthcheck` subcommand the container probe calls: product CLI behaviour |
| `src/server/tests/{crate_graph,source_hygiene,wiring_flows}.rs` | cargo static scans | 28 | LOGIC (not infra) | scan our own sources (layering, hygiene, production callers); no deployment object |
| `src/sync-core/tests/real_stack/*` + `tests/tools/sync-core-suite.sh` | cargo `#[ignore]` + Docker stack | 11 cases | BORDERLINE (rec: keep) | sync client against the real server through Caddy; needs `tests/run.sh --profile core --keep` |
| `src/**/tests/perf*/`, `share_perf`, `media_perf`, `admin_perf`, `scheduler_overhead`, `perf_hot_row`, `perf_publish`, `hold_perf`, `stamp_concurrency`, `read_plan`, `reader_listing`, `maintenance_cascade` | cargo ignored | 26 cases `#[ignore = "NOT-RUN(HW-REF)..."]` | PERF | never run anywhere off the reference host; "informational, never a pass" (e.g. `03_transfer/tests/perf/main.rs`) |
| same dirs, non-ignored cases (e.g. 4 of 7 in `06_sharing/tests/share_perf`) | cargo | few | LOGIC unless wall-clock-only | case by case at deletion time |
| `src/web/tests/*.test.ts` and `src/web/src/**` vitest | vitest | about 633 `it(` lines | LOGIC | bundle scan (no inline script, no foreign URL), tokens, contrast, OpenAPI drift, vault |
| `src/web/tests/e2e/*.spec.ts` (19 files, 75 tests, profile `web`) | Playwright | 75 | LOGIC | sign-in, files, transfer, thumbnails, errors, design shell; needs the Docker stack with Caddy |
| `src/web/tests/e2e/transfer-perf.spec.ts` | Playwright perf | 1 file | PERF | PT-16-4 heap and timing bounds written to `metrics.json` |
| `src/web/tests/e2e/safari/` | Safari runner | n/a | LOGIC (kept) | `NOT-RUN(HW-DEVICE)` off a Mac, never a pass; costs nothing |
| `tests/e2e/` (8 specs, 64 tests) | Playwright acceptance | 64 | LOGIC | MVP acceptance against `scripts/dev/acceptance-up.sh` stack; does not use the Docker test stack |
| `src/mobile` Flutter and Kotlin unit tests (`mobile-test.sh`) | flutter/gradle | n/a | LOGIC | `BackupCore.status` without a server |
| `src/vault-core` native, wasm, uniffi legs | cargo/wasm | n/a | LOGIC | crypto vectors on three targets |

### Decoder container suite (`src/decoder/tests/container`, 74 `#[ignore]` cases, run by `scripts/ci/decoder-suite.sh`)

| File | Cases | Class | Evidence |
|------|-------|-------|----------|
| `it_containment.rs` | 9 | INFRA | IT-10-14..16, 19: child cannot outlive the job, Docker restarts the runner; host twin `tests/containment.rs` (8) and `socket_loop.rs` |
| `it_limits.rs` | 7 | INFRA | IT-10-12 clamps and memory/wall kills measured on containers; unit twin `src/limits.rs` (5 tests) |
| `it_input.rs` | 1 | INFRA | IT-10-17; host twin `tests/safe_open.rs` (3) |
| `it_watchdog.rs` | 5 | INFRA | IT-10-18; host twin `tests/self_abort.rs` |
| `it_nvenc.rs` | 3 | INFRA | IT-10-20 NVENC no-GPU part; host twin `tests/nvenc_probe.rs`; the GPU path (FT-P-28) is not run anywhere |
| `st_isolation.rs` | 1 | BORDERLINE (Q3) | ST-10-1: no route, secret or blob mount inside the decoder (Docker flags) |
| `variants.rs` | 4 | INFRA | AZ-3865 AC-1/2: production flags before any case; stubs exist only in the test variant |
| `pt_photo.rs`, `pt_transcode.rs`, `pt_idle.rs` | 3 | PERF | `#[ignore = "perf: ... REF-CPU4 only"]`; idle case is 14 min |
| `it_media_image.rs`, `it_media_video.rs`, `it_transcode.rs`, `it_corpus.rs`, `it_whitelists.rs`, `it_metadata_bombs.rs`, `it_policy_probes.rs` | 5+3+8+1+3+7+1 = 28 | LOGIC | real ffmpeg and libvips on the shipped image: poster, probe, orientation, pixel limit, transcode, hostile corpus, whitelists; owner keeps "media pipeline" |
| `it_protocol.rs`, `st_arguments.rs`, `st_sniffing.rs`, `st_logs.rs` | 8+2+1+2 = 13 | LOGIC | runner's own logic: handshake and framing, fixed argv, magic-byte sniffing, log sanitising (need the `test-stubs` variant) |

Totals: 33 delete (containment 9, limits 7, input 1, watchdog 5, nvenc 3, variants 4, pt 3, isolation 1 pending Q3),
41 keep.

### Other pipeline, deploy and CI items

| Path | Kind | Count | Class | Evidence |
|------|------|-------|-------|----------|
| `deploy/tests/check-caddyfile.sh` (82 assertions), `check-release-compose.sh` (22), `check-rig-bundle.sh` (51), `check-images.sh` (17) + `scan_layers.py`, `check-db.sh` (8), `check-context.sh`, `check-role-secret-parsing.sh`, `check-from-digests.sh`, `lint.sh`, `lib.sh`, `from-digests.sh`, `context-probe.Dockerfile` | shell/docker | 9 check scripts, 4 support files | INFRA | adapted-config of Caddy, compose files, image users/labels/layers, DB role/volume of a running container; `check-db.sh`, `check-context.sh`, `check-role-secret-parsing.sh` are not wired into CI at all |
| `scripts/ci/deploy-tests.sh`, `scripts/ci/tests/test-deploy-tests*.sh` | runner + its tests | 3 | INFRA | runs the five deploy checks in the `images` job |
| `scripts/ci/tests/test-audit.sh` (10 cases) | shell | 1 | BORDERLINE (rec: keep) | AC-63 date logic of `audit_ignores.py`: expired and 91-day ignores fail, 89-day pass |
| `scripts/ci/tests/test-check-audit-sql.sh` (9) | shell | 1 | BORDERLINE (rec: keep) | seeded statements against `audit_log` must fail: guard of the append-only audit log |
| other `scripts/ci/tests/test-*.sh` (23 of 25) | shell | 23 | INFRA | tests of CI scripts: pinning (24), db-gates (14), no-sql-now (10), coverage, decoder-image, release-symbols (+real), watchdog (+realtime, 2 min of sleeps), secret-scan, it-suite, run-one-test, quiet-flags, mobile seeds, migrations, sqlx-prepare, wasm-vectors, audit-real, coverage-real |
| `scripts/ci/check-*.sh`, `audit.sh`, `check_pinning.py`, `check-audit-sql.sh`, `secret-scan.sh`, `build-wasm.sh`, `check-wasm-vectors.sh`, `check-migrations.sh`, `check-sqlx-prepare.sh`, `coverage_gate.py`, `check-it-suite.sh` | gates | n/a | KEEP (gates, not tests) | per the owner: audit and lint gates stay |
| `scripts/ci/check-decoder-image.sh`, `check-decoder-seccomp.sh`, `decoder_image_inspect.py`, `build-images.sh check` | image gates | n/a | INFRA except `check-release-symbols.sh` | users, labels, layers, tool listing, seccomp probe of built images; `check-release-symbols.sh` (no `OffsetClock` in release binaries, NFT-SEC-38) stays as a gate |
| CI job `pipelines-large` (4 `--ignored` cases: `pipeline_download` AZ-3657 AC-1, `range_memory` AZ-3758 AC-3, `pipeline_media_worker` AC-72, `pipeline_media_streams` PT-08-3) | cargo release | 4 | BORDERLINE (Q5) | streaming hash and flat memory of our own code on 1 GiB; "large", not infra |
| `src/web/ci/web-ci.sh` steps, `bun audit` | gates | n/a | KEEP | lint, typecheck, build, client drift |
| Profiles `desktop`, `android-emu`, `perf`, `lan`, `gpu` in `tests/run.sh` | stubs | 5 names | `perf`, `lan`, `gpu`: INFRA (names only); `desktop`, `android-emu`: keep | all five exit 3 "not available yet"; no test exists behind `perf`/`lan`/`gpu` |
| `NFT-RES-LIM-01..09` (`resource-limit-tests.md`) | spec only | 9 scenarios | n/a | no test file in the repo carries an `NFT-RES-LIM` id (grep) |

## CI table (`.github/workflows/ci.yml`; no Woodpecker files exist in the repo)

| Job / step | Verdict | Reason |
|------------|---------|--------|
| `rust-lint`: toolchain, cache, sqlx-cli, fmt + clippy + offline data | KEEP | lint gate |
| `rust-test` x6 shards: toolchain, cache, nextest + llvm-cov, PG client, media tools, run, upload lcov | KEEP | the logic tests; the 26 perf and the Dockerfile test leave the shards (tiny effect) |
| `rust-test` shards: gnome-keyring + dbus install | KEEP | token keyring tests use a real secret service; our credential storage logic (note: OS-facing, but the owner did not list it) |
| `rust-test` leg `features`: vault, test-clock, `test_hold` | KEEP | logic with feature flags; the test-clock feature is also what the kept consumer stack needs |
| `coverage` | KEEP | quality gate 75% / 90%; unaffected (container cases are not instrumented) |
| `pipelines-large` x4 steps | CHANGE (Q5) | keep the tests, move off the PR gate (nightly or manual) or keep as is |
| `http-api-suite` (`check-it-suite.sh`) | KEEP | IT-11 cases; its per-case max-time budget is a wall-clock assertion (optional later: drop budgets) |
| `cli-suite` (`check-it-suite.sh`, real PostgreSQL) | KEEP | the CLI behaviour tests with a real database |
| `pg18-migrations` | KEEP | up/down/up on an empty PG18: migration logic |
| `supply-chain`: pinning, licence, no-sql-now, db-gates, audit-sql, audit/deny, wasm32 build, gitleaks, secrets-check | KEEP | gates (owner) |
| `supply-chain`: "Tests of the CI scripts" | CHANGE | `run-script-tests.sh` reduced to `test-audit` + `test-check-audit-sql` (Q7), or REMOVE the step |
| `image-build` legs `api`, `worker`, `decoder` (+ decoder buildx cache) | KEEP | the shipped images must build; `decoder` feeds `decoder-suite` |
| `image-build` legs `api-test`, `worker-test` | REMOVE | only the local Docker stack uses them (`tests/run.sh` builds them itself); the `test-clock` code is compiled by the `features` leg |
| `images`: load images | CHANGE | only `api` and `worker` are still needed (for the release-symbols step) |
| `images`: users, labels, health checks, layers (`build-images.sh check`) | REMOVE | `check-images.sh` + `scan_layers.py`: infra |
| `images`: release images contain no `test-clock` symbol | KEEP | gate on a security property (NFT-SEC-38); keep the script, not its tests |
| `images`: decoder image build checks, decoder seccomp, seeded decoder check | REMOVE (seccomp: Q3) | `check-decoder-image.sh` and its real-image test: infra; `check-decoder-seccomp.sh`: keep only if Q3 answers keep |
| `images`: deploy checks, seeded Caddyfile test | REMOVE | `deploy-tests.sh`: Caddyfile, compose, rig bundle, FROM digests (FROM digests: see R11) |
| `decoder-suite` | CHANGE | 74 to 41 cases; drop `DECODER_SUITE_SET=perf` mode; keep `test-stubs` variant build for the 13 runner-logic cases |
| `vault-core` x3 legs, licences, swift step | KEEP | crypto logic on three targets; the swift step is `NOT-RUN(H-MAC)` and costs seconds |
| `mobile`: setup, native build, no-vault, bindings drift, debug/release builds with alignment, `mobile-test.sh` | KEEP | build and Play-store gates plus the Flutter/Kotlin unit tests |
| `mobile`: "Seeded failures" (`test-mobile-checks.sh`) | REMOVE | a test of the gates |
| `web`: wasm, lint, typecheck, vitest, build, client drift, audit | KEEP | web UI unit tests and gates |

Not in CI today: `tests/run.sh` (core, h2, web), Playwright, consumer suites, `tests/e2e`. `environment.md` says `core` runs on every PR and push to `dev`; that is not what `ci.yml` does (docs fix below).

## AC waiver table

Ids are the product ids of `traceability-matrix.md` and the scenario ids of the test specs; "no id" where the docs give none.
Every AC keeps a remaining test; the rows below are the items or steps that lose their only test. Rows marked
"still covered" need no waiver. Grouped by component.

### Edge / Caddy (deployment `deploy/compose/Caddyfile`; components 11 and 16)

| id | Component | Covered by (deleted) | Reason a waiver is reasonable | Proposed waiver text |
|----|-----------|----------------------|-------------------------------|----------------------|
| RESTRICT-16 (Caddy default proxy, buffering off, raised body limit) | deployment | `test_edge_transport`, `test_edge_large_bodies`, `check-caddyfile.sh`, `check-release-compose.sh`, `check-rig-bundle.sh` | These are Caddyfile lines and Caddy's own behaviour, not our code; the live MVP on the rig works behind it (AZ-4448 done: "MVP live on rig, public URL verified") | "Waived 2026-12-02 by the owner: Caddy configuration is not product logic; verified by use on the rig." |
| NFT-SEC-11 steps 1-2 (TLS 1.3 only, ALPN h2, no h3, port 80 redirect); traces AC-54, RESTRICT-11, RESTRICT-16, RESTRICT-22 | deployment | `test_edge_transport.py` (tls, 3 old versions, port 80) | Caddy defaults. AC-54 (apps refuse plain HTTP) also traces to FT-N-26 and NFT-SEC-12, which this proposal does not touch; RESTRICT-22 also to FT-N-26/NFT-SEC-12; RESTRICT-11 also to FT-P-01 and the sync-core tests | "Waived: TLS version and redirect are Caddy's." |
| NFT-SEC-11 step 4 (HSTS max-age >= 31,536,000 on all HTTPS answers) | 11 http_api | `test_edge_transport.py` (20 routes) | still covered by `components/11_http_api/tests/it/middleware/headers.rs` (`every_status_carries_the_fixed_security_headers...` asserts `max-age=31536000` and `nosniff` for 14 statuses; `the_real_server_applies_the_stack_to_the_public_and_internal_listeners`) | none |
| NFT-SEC-19 steps 2-3 (AC-47: hostile download is an attachment with `sandbox`, PNG inline) | 11 http_api | `test_edge_attachment_headers.py` | still covered by `11_http_api/tests/it/content/headers.rs` and `sharing/media.rs` (IT-11-14) | none |
| FT-P-05 step 3 (RESTRICT-11, AC-40: 2 MiB block and 5 GiB through HTTP/2 over TLS 1.3, no 413) | deployment | `test_edge_large_bodies.py` | The block protocol itself stays tested (FT-P-04, FT-N-38 and the Rust transfer tests); only "Caddy does not 413" goes. AC-40 and RESTRICT-11 stay covered | "Waived: the Caddy body limit is a Caddyfile line (see RESTRICT-16)." |
| FT-P-69 step 3 (AC-22, RESTRICT-16, RESTRICT-13) | deployment | `test_edge_large_bodies.py`, `test_doctor_http_checks.py::ac_1` | The 30-minute README install walk is MAN anyway. AC-22 still covered by IT-12-15 and AT-12-1 (`doctor --pre-flight`, `doctor` exit 0) | none for AC-22; RESTRICT-16 row above |
| IT-16-9 header half (AC-47: the web app CSP header on `/`, SPA paths, assets) | deployment + 16 web_app | `test_edge_spa_csp.py`, `check-caddyfile.sh` (CSP equality with `csp.txt`) | The build half (`bundle.test.ts`) and the browser half (`web-session.spec.ts` "IT-16-9 browser half") stay, but the browser half passes vacuously if Caddy sends no CSP. See R4 | "Waived only if the owner declines R4's one-line assertion; otherwise covered by `harness.spec.ts`." |
| NFT-SEC-50 step 5 (AC-79: no TCP to `api:8081` from consumer and Caddy, no Caddy handler for `/api/v1/worker-jobs`) | deployment | `test_edge_listeners.py` | Steps 1-4 stay: `suites/http_api/test_it_11_9_listeners.py` (403 alike on the worker listener, 404 on the public one and through Caddy), Rust `worker/listeners.rs`, `registry/spa.rs`, `ops.rs`. AC-79 stays covered | "Waived: network exposure of port 8081 is Compose/Caddy configuration." |
| IT-11-9 / AC-20 / NFT-SEC-07 (AC-57 IP shown): forged `X-Forwarded-For` through Caddy | 11 http_api | `test_edge_listeners.py::forged_x_forwarded_for` (44 s) | The API's own logic stays covered by `middleware/client_ip.rs` (trusted peer, untrusted peer rotating the header, empty list). Lost: "Caddy replaces the header instead of appending". AC-20 and AC-57 stay covered (`sign_in` suite, FT-N-24) | "Waived: header replacement is a Caddyfile directive; the doctor `proxy` check warns on an empty trusted-proxy list." |
| NFT-SEC-07 step 6 (AC-57: frame-ancestors blocks framing) | 16 web_app | `test_edge_framing.py` | Already `NOT-RUN(NO-SERVICE)`: never passed. No change | none (already NOT-RUN in `not-run.csv`) |
| no id (AZ-4420: web files compressed, `/api` never compressed) | deployment | `test_edge_compression.py` | Caddy's `encode`; "no compression oracle on `/api`" is the absence of a directive | "Waived: Caddyfile directive." |
| no id (realtime WebSocket upgrade through Caddy; `contracts/11_http_api/realtime.md`) | deployment | `test_edge_realtime.py` | The feature is covered by Rust `pipeline_realtime.rs` and `src/web/tests/e2e/web-live`/`tests/e2e/tests/web-live.spec.ts`; Caddy's upgrade route is config | "Waived: proxy route config." |

### Doctor (component 12, if Q1 = delete)

| id | Component | Covered by (deleted) | Reason | Proposed waiver text |
|----|-----------|----------------------|--------|----------------------|
| AZ-4023 AC-1..5 (no product id) and IT-12-15 | 12 operator_cli / 11 http_api | `suites/doctor/test_doctor_http_checks.py` (6) | still covered by `11_http_api/tests/it/doctor/mod.rs` (8 tests: TLS 1.3 + h2 proxy ok and nothing changed, plain http, unresolvable name, TLS 1.2 proxy, no-h2 proxy, 1 MB body limit named 413, empty trusted-proxy list, secret never in a finding) and `server/tests/doctor_command.rs`, `doctor_findings.rs`, `doctor_preflight.rs`; AT-12-1 stays in `operator_cli` | none. Only unique loss: "no known token in `doctor --json` of the real stack" (AC-5); Rust covers the secret-in-URL case. Optional: move that one case into `operator_cli` |

### Decoder (component 10; cases deleted: containment, limits, input, watchdog, nvenc, variants, perf, isolation)

| id | Component | Covered by (deleted) | Reason | Proposed waiver text |
|----|-----------|----------------------|--------|----------------------|
| AC-25 sandbox parts: NFT-SEC-29 steps 1-3 (`network_mode: none`, no secrets in env, no blob mount, 6 of 6 connections fail), step 2 flags; ST-10-1; RESTRICT-13, RESTRICT-28 | 10 decoder / deployment | `st_isolation.rs`, `variants.rs` (AZ-3865 AC-1/2), `check-decoder-seccomp.sh` | Docker flags in `compose.dev.yml` / `compose.yml` and the seccomp JSON, not our code. AC-25 stays covered by IT-10-2, IT-10-17 (`safe_open.rs`), ST-10-2/3/4 and FT-N-07/NFT-SEC-28/29 step 6 (kept media cases). Depends on Q3 | "Waived: deployment sandbox flags are Docker's; see Q3 for the smoke check." |
| IT-10-15 (NFT-SEC-45 step 3: ptrace and `process_vm_*` denied by seccomp) | 10 decoder | `it_containment.rs`, `check-decoder-seccomp.sh` | kernel/seccomp behaviour; "runner not dumpable" half is unit-level | same |
| IT-10-12 (limits clamp and kill in a container; ST-10-2 part; NFT-RES-LIM-04) | 10 decoder | `it_limits.rs` (7) | clamp arithmetic stays in `src/limits.rs` (5 tests) and kills in `tests/video_kills.rs`; cgroup enforcement is Docker's | "Waived: container enforcement of limits." |
| IT-10-14, IT-10-16, IT-10-19 (AC-71, AC-25, NFT-SEC-45 steps 1, 2, 4, 5, NFT-RES-36) | 10 decoder | `it_containment.rs` (9) | still covered by host tests `tests/containment.rs` (kill-all, `work/` removed, hostile-class ends the runner), `socket_loop.rs` (cancel, socket loss); AC-71 stays covered (also NFT-RES-36 via `suites/media/test_worker_crash.py`). Lost: "Docker restarts the runner" | "Waived: restart policy is Docker's." |
| IT-10-17 (AC-25), IT-10-18 | 10 decoder | `it_input.rs`, `it_watchdog.rs` | still covered by `tests/safe_open.rs`, `tests/self_abort.rs` and `watchdog.rs` (they carry the ids) | none |
| IT-10-20 NVENC part (AC-28, v1.1; NFT-RES-LIM-09; FT-P-28) | 10 decoder | `it_nvenc.rs` (3) | no-GPU path still covered by host `tests/nvenc_probe.rs`; the GPU path (FT-P-28, NFT-RES-LIM-09) was never run (needs REF-NV) | "Waived: GPU hardware tier." |
| PT-10-1 (AC-10, NFT-PERF-13), PT-10-2 (AC-11, AC-44, NFT-PERF-15/16/20), PT-10-3 (AC-45, NFT-PERF-21) | 10 decoder | `pt_photo.rs`, `pt_transcode.rs`, `pt_idle.rs` | counted only on REF-CPU4, never run in CI or locally; correctness parts stay in IT-10-8/9 (`it_transcode.rs`: maxrate, stalled ffmpeg killed) | perf block below |

### Supply chain and deploy checks (deleted tests, gates stay)

| id | Component | Covered by (deleted) | Reason | Proposed waiver text |
|----|-----------|----------------------|--------|----------------------|
| RESTRICT-30, NFT-SEC-37 (pinned actions and images) | CI | `test-check-pinning.sh` (24 cases), `lint.sh` FROM-digest check | the gate `check-pinning.sh` runs on every PR and fails on a violation; only the proof that the gate can fail goes. FROM digests of Dockerfiles: see R11 | "Waived: the gate itself is the check." |
| AC-63, NFT-SEC-35, NFT-SEC-36 (advisory gates, ignore dating) | CI | `test-audit.sh`, `test-audit-real.sh` | `audit.sh` + `cargo audit/deny` stay as the gate. If Q7 keeps `test-audit.sh`, no waiver; `test-audit-real.sh` needs the network and a scratch workspace | none (or "Waived: gate itself") |
| NFT-SEC-36 (release images signed, listed and clean) | release | `check-images.sh`, `scan_layers.py`, `check-decoder-image.sh` | signing is the release workflow; layer and tool listing are image content checks | "Waived: image content checks; signing is release-workflow." |
| NFT-SEC-38, FT-N-35 (no test clock in release binaries) | CI | `test-check-release-symbols*.sh` (two release builds each) | the gate `check-release-symbols.sh` stays in the `images` job | "Waived: the gate itself is the check." |
| NFT-SEC-46 (api role cannot change schema; worker has no DB access) | 12 / deployment | `check-db.sh`, `check-role-secret-parsing.sh` | still covered by `suites/operator_cli` ST-12-4 (api role cannot change the schema) | none |
| AZ-3868, AZ-4444, AZ-4447, AZ-4448 ACs (compose files, rig bundle) | deployment | `deploy/tests/*` | task-local ACs, no product id | "Waived: deployment config, verified on the rig." |

### Perf tier (Q4; 26 Rust cases + 3 decoder + 5 consumer + 1 web spec; never a PASS off the reference host)

| PT case(s) | Product AC | Test (deleted) |
|------------|-----------|----------------|
| PT-01-1 | AC-1, AC-21 | 01_identity perf |
| PT-02-1, PT-02-3, PT-02-4 | AC-6; AC-69, AC-5; AC-40, AC-74 | `02_tree` `reader_listing`, `perf_publish`, `maintenance_cascade` |
| PT-03-1..4 | AC-2, AC-38; AC-4; AC-40; AC-43, AC-2 | `03_transfer/tests/perf` (4) |
| PT-04-1..4 | AC-43; AC-2, AC-43; AC-38, AC-2; AC-24 | `04_blobstore/tests/perf` (4) |
| PT-05-1..4 | AC-69, AC-5; AC-5, AC-35; AC-1; AC-5 | `05_sync_feed` (4) |
| PT-06-1..3 | AC-12; AC-12; AC-20 | `06_sharing/tests/share_perf` (3 ignored) |
| PT-07-1, PT-07-2, PT-07a-1 | AC-1; AC-27; AC-74, AC-39 | `07_admin`, `07a_quota` |
| PT-08-1..3 | AC-10; AC-10; AC-72 | `08_media_jobs/tests/media_perf` (2), `pipeline_media_streams.rs` (1) |
| PT-09-1..3 | AC-10; AC-11; AC-25 | `suites/worker/test_pt_09_*` (3) |
| PT-10-1..3 | AC-10; AC-11, AC-44; AC-45 | decoder `pt_*` (3) |
| PT-12-1, PT-12-2 | AC-22; AC-68 | `suites/operator_cli/test_pt_12_*` (2), `scheduler_overhead.rs` |
| PT-16-4 | AC-50, AC-51 (heap) | `transfer-perf.spec.ts` |

Every one of these ACs also traces to at least one functional scenario (see the matrix), so the AC keeps a test; what is
waived is the numeric budget (p95 times, throughput, heap, CPU percent). Proposed waiver text, once for the block:
"Waived 2026-12-02 by the owner: performance budgets measured only on reference hardware (REF-SRV, REF-CPU4); tests were
`NOT-RUN(HW-REF)` since creation and never gave a PASS. Functional behaviour of each AC stays tested." The specs
`performance-tests.md` (NFT-PERF-01..30) and `resource-limit-tests.md` (NFT-RES-LIM-01..09) have almost no
implementation (`NFT-RES-LIM` appears in no code file), so they become the waived record.

## Borderline items needing the owner

1. **Doctor consumer suite (6 cases + 8 fixture files).** Product behaviour of the CLI the owner keeps, but the same seven
   faults run in Rust at `11_http_api/tests/it/doctor/mod.rs` with real TLS stand-ins, and `AT-12-1` stays. Recommend DELETE
   the suite and its fixtures (`compose.doctor.yml`, `doctor-proxy/`, `api-variants/doctor-*.yml`, the `doctor-*` names in
   `ctl_operator.py` and `test_ctl_operator.py`). Optional: move the "no token in `doctor --json`" case into `operator_cli`.
2. **Decoder container suite split.** Recommend delete the 33 hardening, GPU and perf cases; keep the 28 media cases (the
   owner keeps "media pipeline"; they test the shipped image's ffmpeg/libvips build and the hostile corpus) and the 13
   runner-logic cases. Note: the host-process decoder tests do not use the shipped ffmpeg build with its demuxer
   whitelists, so the media cases are the only tests of that build.
3. **Decoder sandbox smoke.** After deletion nothing checks that the deployed decoder has no network, no secrets, no blob
   mount, seccomp, cap-drop. Options: (a) accept (waiver W above); (b) keep `check-decoder-seccomp.sh` (1 `docker run`,
   seconds) and `st_isolation.rs` (1 case) as the only sandbox checks. Recommend (b): a hostile-media decoder is the one
   place where the product's own security rests on a deployment flag.
4. **Perf tier.** Recommend delete the 26 ignored Rust cases, 3 decoder, 5 consumer NOT-RUN cases, `transfer-perf.spec.ts`,
   and the `perf`/`lan`/`gpu` profile names; keep the functional cases in those directories. Also consider (not proposed
   here) the wall-clock-bound tests in the normal shards (`image_bounds`, `probe_bounds`, the `nextest.toml` overrides), a
   known flake source.
5. **`pipelines-large` (4 cases, 1 GiB, release build, 40 min cap).** They test our streaming and memory code, so they are
   logic, but they are slow. Recommend keep the tests, take the job off the PR gate (nightly or manual). Alternative:
   keep as is; or delete (waives AZ-3657 AC-1, AZ-3758 AC-3, AC-72 at 1 GiB, PT-08-3).
6. **sync-core real-stack cases (11, `src/sync-core/tests/real_stack`, `tests/tools/sync-core-suite.sh`).** The client logic
   against the real server, but through Caddy and Docker. Recommend KEEP; they are the reason `tests/run.sh --profile core --keep`
   stays usable.
7. **CI-script tests.** Recommend delete 23 of 25, keep `test-audit.sh` (AC-63 date logic) and `test-check-audit-sql.sh`
   (audit log append-only guard). `run-script-tests.sh` then runs two files. Alternative: delete all 25.
8. **Deploy-owned security guards** (R4, R6, R11, R12): see Risks for each recommendation.
9. **Spec files:** delete `performance-tests.md` and `resource-limit-tests.md`, or keep them with a header "WAIVED
   2026-12-02". Recommend the second; ids in the traceability matrix then read WAIVED instead of Covered.
10. **Unrelated finding, no action proposed:** `environment.md` says `core` runs on every PR; `ci.yml` never runs
    `tests/run.sh`. Decide separately whether CI should run `core` now that the suites are smaller.

## Docs to change

| File | Change |
|------|--------|
| `_docs/02_document/tests/environment.md` | Tiers: drop `C-REF`, `C-LARGE`, `perf`, `lan`, `gpu` (rows in "Where each tier runs", "Test Execution", "CI/CD Integration", the profile list, the `wan-shaper`, `load-gen`, `mock-update-server` rows, "Which CI runner runs what", "ACs and RESTRICT items this environment supports" lists). Keep `C`, `web`, `desktop`, `android-emu`, `H-*` until the owner rules on the lab tiers. Fix "`core` on every PR": CI does not run it. Remove the `caddy` row's "checked by" wording and the doctor fault-proxy lines in Networks. |
| `_docs/02_document/tests/traceability-matrix.md` | Add WAIVED counts to the summary table (it already has a WAIVED column, now 0) and the "Uncovered Items Analysis" table (empty now): one row per waiver above. Mark the perf rows Covered (functional) / budget waived. |
| `_docs/02_document/tests/{blackbox,security,resilience}-tests.md` | Mark the waived steps (NFT-SEC-11 steps 1-2, NFT-SEC-50 step 5, FT-P-05 step 3, FT-P-69 step 3, NFT-SEC-29, NFT-SEC-45 step 3). |
| `_docs/02_document/tests/performance-tests.md`, `resource-limit-tests.md` | Header "WAIVED 2026-12-02" (Q9) or delete. |
| `_docs/02_document/tests/spec-gaps.md`, `gap-decisions.md` | Record the owner decision and link this file (they are where "owner decision" rows live). |
| `_docs/02_document/components/10_decoder/tests.md` | IT-10-12, 14, 15, 16, 19, ST-10-1, PT-10-1..3 rows: "waived"; the "As built" notes naming `container/it_*.rs`. |
| `_docs/02_document/components/16_web_app/tests.md` | IT-16-9 "As built": drop `test_edge_spa_csp.py`; name the R4 assertion if accepted. |
| `_docs/02_document/components/{02,03,04,05,06,07,07a,08,09,12,13}/tests.md` | PT rows: waived, with the removed test names (the "As built" lines). |
| `_docs/02_document/components/12_operator_cli/tests.md`, `11_http_api/tests.md` | IT-12-15 "As built" (doctor suite removed); IT-11-9 note "through Caddy" now by `suites/http_api` only. |
| `_docs/02_document/deployment/containerization.md` | References to `check-caddyfile.sh`, the edge suite and `deploy/tests`. |
| `_docs/04_deploy/ci_cd_pipeline.md` | "Local pre-push checks" table: rows for `src/decoder` (41 cases), `scripts/ci/**` (2 script tests), `deploy/**` (`deploy-tests.sh` gone). |
| `_docs/05_security/infrastructure_review.md`, `_docs/04_deploy/{rig_runbook,mvp_runbook}.md` | Mentions of `deploy/tests` and `check-rig-bundle.sh`. |
| `scripts/ci/README.md` | Sections for the deleted scripts and tests, `pipelines-large`. |
| `tests/README.md` | Edge/doctor/caddyfile mentions, "What `core` starts" (Caddy line), the web profile's "Caddy stopped" self-check (remove with Caddy tests; it is a harness self-test), profile list, run time ("about 30 s" is the self-tests, not the suites). |
| `_docs/02_tasks/backlog/` | Close as moot: `core-stack-large-cases-tier`, `e2e-proxy-inspection`, `test-stack-trusted-proxies`, `mvp-caddyfile-check-remaining-pins`, `decoder-suite-host-speed-cases`; review `release-compose-open-decisions`, `decoder-suite-reuse-test-image`, `tests-shared-perf-measurement-kit`, `test-suites-open-decision-convention`. |
| `src/.config/nextest.toml` | The `binary(container)` and `image_bounds`/`probe_bounds` overrides (the first stays while any container case runs). |
| `src/components/11_http_api/tests/it_cases.txt`, `src/server/tests/it_cases.txt`, `it12_coverage_map.md`, `cli_suite/coverage_map.rs` | Check that no listed IT case names a deleted test (the CI `missing-case` check fails otherwise). None of the deletions in this proposal is an IT-11 or IT-12 case. |
| Rules the repo carries | None: the repo has no `.claude/`, `AGENTS.md` or rules directory. The waiver rule lives in the user-level `quality-thresholds.md`, so the waivers are recorded in the traceability matrix. |

Memory-worthy facts after the change: `tests/run.sh --profile core|h2|web`, `reset`, `rerun`, `down` and
`tests/tools/check-reset.sh` keep working unchanged; Caddy stays in the stack as transport; CI never runs `tests/run.sh`;
`perf`, `lan`, `gpu` profile names go; `desktop` and `android-emu` stay stubs (exit 3); the consumer run default
(`E2E_PYTEST_ARGS` empty) runs `selftests` and `suites`.

## Risks (infra-looking checks that guard a security property of OUR product)

| # | Property | Where it is tested today | After deletion | Recommendation |
|---|----------|--------------------------|----------------|----------------|
| R1 | The API sends HSTS (1 year) and `nosniff` on every answer, no CORS | `test_edge_transport.py` and Rust `middleware/headers.rs` | still tested in Rust | delete the edge case |
| R2 | Worker routes are 404 publicly, internal and ops listeners not exposed, no routing by an internal Host name | `test_edge_listeners.py`; Rust `worker/listeners.rs`, `registry/spa.rs`, `ops.rs`; kept `suites/http_api/test_it_11_9_listeners.py` | API layer and the through-Caddy 404 stay; "Caddy listens on no internal port" and hostile `Host` routing at Caddy go | delete the edge case |
| R3 | A client cannot plant its address with a forged `X-Forwarded-For` (rate limits per address, device approval IP) | `test_edge_listeners.py`; Rust `middleware/client_ip.rs` | API logic stays; "Caddy replaces, not appends" is untested | delete; the kept doctor `proxy` check warns on an empty trusted-proxy list |
| R4 | The web app CSP (`default-src 'self'` ... `frame-ancestors 'none'`) is on every SPA answer | only Caddy sends it (`deploy/compose/csp.txt`); tested by `test_edge_spa_csp.py` and `check-caddyfile.sh` | **nothing fails if it weakens or disappears**; the Playwright "no CSP violation" checks pass without a policy | keep as a cheaper test inside the web Playwright harness: one assertion on the `Content-Security-Policy` header of `/` equal to `csp.txt` (about 10 lines in `harness.spec.ts`), then delete the edge case. Alternative: make the API send it (a code change) |
| R5 | Hostile uploads are attachments with `sandbox` and `nosniff`, never inline | `test_edge_attachment_headers.py`; Rust `content/headers.rs` | still tested in Rust | delete the edge case |
| R6 | The decoder has no network, no secrets, no blob mount, seccomp, cap-drop, read-only root | `st_isolation.rs`, `variants.rs`, `it_containment.rs`, `check-decoder-seccomp.sh` | **unverified** | keep `check-decoder-seccomp.sh` + `st_isolation.rs` (Q3) |
| R7 | The release binaries carry no test clock (anyone with API access could skip retention) | `check-release-symbols.sh` (gate) + two tests of it | gate stays | delete the tests, keep the gate and its `images` step |
| R8 | Secrets and `.env` do not reach image layers or the build context | `check-images.sh` + `scan_layers.py` (in CI), `check-context.sh` (manual) | not checked; gitleaks still scans the repo | delete; `.dockerignore` and gitleaks remain. If the owner wants one image-content check, keep `scan_layers.py` |
| R9 | DB roles: the api role cannot change the schema | `check-db.sh` (manual), `ST-12-4` in `operator_cli` | still tested by `ST-12-4` | delete `check-db.sh` |
| R10 | `audit_log` is append-only for the API role | `check-audit-sql.sh` gate + its test | gate stays | keep the gate and its test (Q7) |
| R11 | Every Dockerfile `FROM` is pinned by digest (RESTRICT-30) | `lint.sh` / `from-digests.sh` in the `images` job | `check-pinning.sh` covers workflows and workflow images only, not Dockerfiles | keep `from-digests.sh` as a no-Docker step of `supply-chain` (a `grep`), delete `lint.sh` and `check-from-digests.sh` |
| R12 | The live MVP rig publishes Caddy on 127.0.0.1 only and nothing else (`mvp_exposure_review.md`) | `check-rig-bundle.sh`, `check-release-compose.sh` (compose `config`) | a compose edit could expose a port without a failing check | owner call: delete as infra (default), or keep the `ports:` assertions as a 10-line step. Recommend delete if the runbooks stay the control |

## Order of work

Each commit message: `[<tracker id>] <summary>`, local checks per commit: `scripts/ci/check-pinning.sh` when `ci.yml`
changes, `scripts/ci/check-it-suite.sh` (cases list), `cargo fmt`/clippy on touched Rust files, `shellcheck` and
`bash -n` on touched scripts, `tests/run.sh --profile core` narrowed with `E2E_PYTEST_ARGS` to the suites that remain.

1. **Waivers and spec marks**: traceability matrix WAIVED rows, `spec-gaps.md`/`gap-decisions.md` decision entry, spec
   headers. No code change. Owner approves the waiver table before step 2.
2. **Edge suite and stack self-tests**: delete `suites/edge/`, `selftests/stack/test_sut_edge.py`, `test_isolation.py`; add
   the R4 assertion (if accepted) in the same commit so CSP coverage never drops. Update `tests/README.md`.
3. **Doctor suite**: delete `suites/doctor/`, `compose.doctor.yml`, `doctor-proxy/`, `api-variants/doctor-*.yml`, the
   ctl `api-variant` entries and their ctl tests.
4. **Deploy checks and `images` job**: delete `deploy/tests/*` (keep `from-digests.sh` per R11), `deploy-tests.sh`,
   `test-deploy-tests*.sh`; edit `ci.yml` `images` (keep load + release-symbols; drop the rest); drop the `api-test` and
   `worker-test` legs of `image-build`; fix `build-images.sh` and its README.
5. **CI-script tests and `mobile` seeds**: delete 23 test scripts and their fixtures, cut `run-script-tests.sh` to two,
   drop the mobile seeds step; update `ci_cd_pipeline.md` and `scripts/ci/README.md`.
6. **Decoder container hardening**: delete the 33 cases and their helpers if unused (`perf.rs`, `variants.rs`, `flags.rs` may
   still be needed by the kept cases: check with `cargo test --no-run`), the `perf` mode of `decoder-suite.sh`, and the
   `scripts/ci/check-decoder-image.sh` family; the first Docker run after this commit proves the 41 remain green.
7. **Perf tier**: delete the 26 ignored Rust cases and the perf-only support files, the 5 consumer NOT-RUN cases, `transfer-perf.spec.ts`,
   the `perf`/`lan`/`gpu` names in `run.sh`; run the full workspace suite once (it is the one full gate for the whole series).
8. **`server_info_version.rs` third test** and the Dockerfile read helper (own commit, it is a Rust change).
9. **Docs sweep and backlog closure** (table above); the `core` run time and CI times get measured on the first runs and
   written into the commit message.

Expected effect (estimates; measure at the end): test cases removed 64 INFRA + about 35 PERF + 6 doctor = about 105; shell
checks removed 9 deploy + 23 script tests; kept consumer suites untouched; `core` shorter by at least 7.3 min measured
(edge) plus doctor; CI: `images` job from 7 steps to 2, `image-build` from 5 legs to 3, `supply-chain` loses its script-tests step,
`decoder-suite` from 74 to 41 cases, shards lose the `#[ignore]` perf files from compilation only.

## Decisions and status

Owner decisions of 2026-12-02 (executed in AZ-4457; decision entry `gap-decisions.md` row 38, waiver list in `traceability-matrix.md` "Uncovered Items Analysis"):

| Question | Owner answer |
|----------|--------------|
| Q1 doctor consumer suite | DELETE (suite, `compose.doctor.yml`, `doctor-proxy/`, `api-variants/doctor-*.yml`, the ctl entries) |
| Q2 decoder container suite | DELETE the 33 hardening, GPU and perf cases; keep the 28 media and 13 runner-logic cases |
| Q3 decoder sandbox smoke | DELETE it too (`check-decoder-seccomp.sh`, `st_isolation.rs`): no sandbox check stays; the sandbox parts of AC-25 are WAIVED (not the recommendation) |
| Q4 perf tier | DELETE (26 Rust, 3 decoder, 5 consumer, `transfer-perf.spec.ts`, the `perf`/`lan`/`gpu` profile names); budgets WAIVED |
| Q5 `pipelines-large` | KEEP the tests, move the job off the PR gate to nightly |
| Q6 sync-core real-stack cases | KEEP |
| Q7 CI-script tests | KEEP `test-audit.sh` and `test-check-audit-sql.sh`, delete the other 23 |
| Q8 security checks | CSP assertion moved into web Playwright (`harness.spec.ts`); FROM-digest check kept as a no-Docker `supply-chain` step; rig loopback and secrets-in-layers checks deleted |
| Q9 spec files | `performance-tests.md` and `resource-limit-tests.md` marked WAIVED 2026-12-02, not deleted |
| Item 10 (`core` not run by CI) | stated in `environment.md`, nothing decided |
| All other borderline items | followed the recommendation |

Docs changed by the docs part of AZ-4457 (this file's "Docs to change" table, docs rows): `environment.md` (tiers, where each tier runs, CI), `traceability-matrix.md` (WAIVED rows and marks), `gap-decisions.md` (decision entry), `spec-gaps.md` (pointer), `blackbox-tests.md`, `security-tests.md` (waived steps), `performance-tests.md`, `resource-limit-tests.md` (WAIVED header), `components/*/tests.md` (decoder, web app, http_api, operator_cli, PT sections), `deployment/containerization.md`, and the header note of the done task specs whose acceptance tests were deleted. Not part of the docs part (other workers of AZ-4457): `_docs/04_deploy/ci_cd_pipeline.md`, `_docs/04_deploy/{rig_runbook,mvp_runbook}.md`, `_docs/05_security/infrastructure_review.md`, `scripts/ci/README.md`, `tests/README.md`, `src/.config/nextest.toml`.

Backlog (`_docs/02_tasks/backlog/`) closed as moot: `core-stack-large-cases-tier`, `e2e-proxy-inspection`, `test-stack-trusted-proxies`, `mvp-caddyfile-check-remaining-pins`, `tests-shared-perf-measurement-kit`. Kept: `decoder-suite-host-speed-cases` (two deleted-case bullets removed), `decoder-suite-reuse-test-image`, `decoder-compile-only-whitelisted-decoders`, `test-suites-open-decision-convention`, `e2e-hostile-class-decoder-restart-trigger` (one-line note), `release-compose-open-decisions` (a deploy decision). One line of reason each: `gap-decisions.md` row 38.

