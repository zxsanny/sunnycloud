# Proposed Gap Decisions (awaiting owner confirmation)

The five scenario files list gaps (G-1.. in blackbox, G in performance/resource-limit, G-R/G-S in resilience/security, environment/test-data gaps). These are the ones that block or blur a pass/fail verdict, with a proposed default. On approval they are written into `acceptance_criteria.md`, `restrictions.md` and `results_report.md`, and the matching BLOCKED scenarios are unblocked.

| # | Gap | Proposed default |
|---|-----|------------------|
| 1 | AC-56 says "10 negative callbacks" but lists 12 cases | Say 12; all 12 must pass |
| 2 | Refresh-token reuse grace: 30 s (AC) vs 10 s (research) | 30 s |
| 3 | "Compliant" video (never re-encoded) | H.264 High profile or lower, long side at most 1920 and short side at most 1080 (orientation independent), at most 10 Mbit/s video, AAC audio, SDR (BT.709). Index at the front: served as is. Index at the end with compliant codecs: lossless remux (stream copy, index moved to the front), never a re-encode (decisions 2 and 3, 2026-11-04) |
| 4 | Hostile names: what the server accepts and what the 40 cases per OS expect | Server rejects `/`, NUL, `.` and `..`, control characters and bidi-control characters; accepts everything else, including Windows-reserved names and case variants. A client that cannot represent a name on its OS saves it under a `%XX`-escaped name (decision 9), reports it, and never writes outside the sync root or overwrites a file |
| 5 | AC-20 numeric limits | Device approval: 5 wrong attempts per approving session, 20 per account per hour, 50 per IP per hour. Share passwords: 10 wrong attempts per link per 10 min. Invalid share tokens: 100 per minute per IP. Failed sign-in steps: 10 per minute per IP |
| 6 | Job lease, retries, orphan sweep | Lease 5 min, 3 attempts; upload reaper expires sessions after 24 h; orphan blobs older than 48 h are swept |
| 7 | Timeouts and headers | Postgres outage recovery within 60 s of the database returning; provider call timeout 10 s; HSTS max-age one year; account deletion completes within 15 min of the request |
| 8 | After a database restore, files deleted after the backup point | Resync uploads local-only files and downloads server-only files; nothing is deleted except through the mass-delete guard |
| 9 | Are thumbnails and transcodes encrypted at rest? | Yes, every blob including derived ones |
| 10 | Missing thresholds | 4 KiB range read ≤ 5 ms p95; NVENC at least 1.3x faster than CPU on the 1080p clip; desktop initial hashing uses at most 25% of one core while the user is active; scrub keeps transfers at ≥ 90% of baseline; decoder limits 2 CPU / 2 GiB / 120 s for photos and 4 CPU / 4 GiB / 40 min for video; vault unlock ≤ 1 s native and ≤ 2 s in the browser |
| 11 | Inline-display allowlist | image/jpeg, png, gif, webp, avif, and video/mp4, video/webm; everything else (including PDF) is an attachment |
| 12 | Registration allowlist | Single-use invite tokens in v1.0; an optional config list of verified email addresses; email matched only at redemption |
| 13 | Edited photo to original link | Linked when the same asset ID on the device has a new content hash (Android MediaStore ID); otherwise treated as a new file |
| 14 | Reference hardware and workload definitions | REF-SRV: 8 physical cores, 32 GB RAM, NVMe, 1 GbE. AC-1 mix: 70% idle long-poll sessions, 20% small-file edits, 10% large transfers. "100 background uploads" = 100 concurrent 100 MiB uploads. AC-5 clock starts when the file is closed on device A and ends when device B has the complete verified file |
| 15 | Server clock control for the 7-, 90- and 91-day tests | The server reads time through an injectable clock; the test image exposes control endpoints that do not exist in release builds (see row 24) |
| 16 | Android token backup, vault passphrase minimum, vault freshness | Android token excluded from backups; vault passphrase of at least 12 characters with a strength check; vault freshness caveat documented |
| 17 | Batch-commit retries and interrupted upgrade | Batch commit is idempotent by client-supplied commit ID; an interrupted upgrade rolls back the migration transaction and refuses to start until re-run |

## Round 2: remaining blocked scenarios (proposed, awaiting owner confirmation)

After the first round of defaults, 5 scenarios are fully blocked and 2 are partly blocked. They are the only reason Phase 3 of the test-spec gate cannot pass. Every AC is already covered by at least one other test; RESTRICT-26 is the only restriction with no runnable test.

| # | Scenario | Gap | Proposed default |
|---|----------|-----|------------------|
| 18 | FT-P-75, RESTRICT-26 | macOS permission denied behavior [v1.1] | When macOS denies access to a folder, the tray and settings window show "access denied: allow access in System Settings" within 10 s, the other folders keep syncing, and syncing of that folder resumes within 10 s after permission is granted |
| 19 | FT-P-22 | HEIC/EXIF orientation tolerance | Thumbnail dimensions swap correctly for orientations 5-8, and the thumbnail matches a reference render with SSIM ≥ 0.95 |
| 20 | FT-P-30 | Samsung and Xiaomi limits | With battery exemption on and Wi-Fi: p95 ≤ 5 min; results are published per device in the docs. A run without the phones is `NOT-RUN(HW-DEVICE)` |
| 21 | FT-P-33 | Live Photo [v1.1] | Deferred to v1.1 with its fixture: a Live Photo is stored as one asset with a linked still and video; the scenario is written when v1.1 is planned |
| 22 | FT-P-60 | Include/exclude pattern grammar | gitignore-style patterns relative to the pair root: `*`, `**`, `?`, leading `/` anchors, trailing `/` for folders, `!` negation; an excluded path is never uploaded, downloaded or deleted |
| 23 | FT-N-30 | Existing sessions with no internet | Existing sessions and device tokens keep working; only new sign-ins need the provider |
| 24 | FT-N-35 | Clock endpoint | `POST /test/clock` with `{"advance_seconds": N}` (harness to API) and `GET /internal/v1/test/clock-offset` (supervisor reads the same offset) exist only in the `-test` image and return 404 in release builds |
| 25 | FT-N-37 | Passphrase strength | At least 12 characters and a zxcvbn score of at least 3 (superseded: `restrictions.md` now requires score 4 or a generated passphrase) |
| 26 | NFT-SEC-09 | State-changing request with a cookie but neither `Origin` nor `Sec-Fetch-Site` | Rejected with HTTP 403 |
| 27 | NFT-SEC-21 | Largest file a Firefox or Safari download is verified for | Hash-verified in the browser up to 2 GiB; above that the page says "not verified in the browser" |

## Round 3: owner decisions of 2026-11-04 that change test expectations (`component-decisions.md` wins)

| # | Decision | Test consequence |
|---|----------|------------------|
| 28 | 1 (AC-53) | Android limited access shows "N photos visible, tap to allow more"; no "of M" (FT-P-35, DS-21) |
| 29 | 2, 3 (media) | Compliance bound is orientation independent; a compliant clip with the index at the end is remuxed, not re-encoded (FT-P-25, NFT-PERF-17, DS-35). Video poster frame at 1 s, or 10% of the duration for clips under 10 s (FT-P-23) |
| 30 | 4 (restore) | `admin restore` into a deleted folder lands in "Restored" at the root (FT-P-18) |
| 31 | 5 (epoch) | `doctor` reports Fail (not a warning) for a missing epoch bump detected from the `.epoch` marker on the blob volume, and `serve` refuses to start (NFT-RES-07) |
| 32 | 6 (scrub) | Scrub summaries are audit events and metrics, no new table (FT-P-43) |
| 33 | 7 (mobile scope) | No Android file browser or download in v1.0 (FT-N-31) |
| 34 | 8 (updater) | Offline-signed update manifest (two pinned Ed25519 keys, version, per-OS SHA-256, serial, expiry) from GitHub Releases, source fixed at build time (NFT-SEC-33, DS-31) |
| 35 | 12, 13 (deployment) | One API process; Caddy to API over h2c; worker listener `:8081`; two decoder containers; DB roles `sunnycloud_migrator` and `sunnycloud` only, the worker has no database login (environment.md, NFT-SEC-46) |
| 36 | 15 (conflict copy) | Device label in the conflict-copy name is the committing device (FT-P-10); share links target files only (FT-N-31) |
| 37 | 17 (CLI names) | `admin keycheck-init`, `admin rewrap`, `admin media-requeue`, `doctor`, `key-check` as in `components/12_operator_cli/description.md` |

## Round 4: owner decision of 2026-12-02, infrastructure tests removed (AZ-4457)

| # | Decision | Test consequence |
|---|----------|------------------|
| 38 | "I don't need infra tests. I need business logic tests, not integration layer tests." Infrastructure behaviour (Caddy, TLS, Docker flags, seccomp, compose, images, CI scripts, hardware performance budgets) is not product logic. | The tests of it are deleted and every AC, restriction or scenario step left without a test is WAIVED 2026-12-02 (list below). Analysis and inventory: `infra_tests_removal_proposal.md`. Executed in AZ-4457. |

**Deleted:** the Docker edge suite (`tests/consumer/suites/edge`) and the stack self-tests `test_sut_edge.py`, `test_isolation.py`; the Docker doctor suite (`suites/doctor`, `compose.doctor.yml`, `doctor-proxy/`, `api-variants/doctor-*.yml`); the `deploy/tests` checks; 23 of 25 `scripts/ci/tests` scripts (kept: `test-audit.sh`, `test-check-audit-sql.sh`); the 33 decoder container cases (containment, limits, input, watchdog, NVENC, variants, perf) and the decoder sandbox smoke (`check-decoder-seccomp.sh`, `st_isolation.rs`; no sandbox check stays); the perf tier (26 ignored Rust cases, 3 decoder cases, 5 consumer NOT-RUN cases, `transfer-perf.spec.ts`, the `perf`, `lan`, `gpu` profile names); the rig loopback and secrets-in-layers checks; the third test of `server_info_version.rs`.

**Kept:** all other Rust workspace tests, the consumer API/CLI/media/worker/quota/share/sign-in/first-run suites, the 28 decoder media cases and 13 runner-logic cases, web vitest and Playwright, `tests/e2e`, the 11 sync-core real-stack cases, `pipelines-large` (moved to a nightly job), every CI gate (cargo audit/deny, clippy, fmt, audit-log SQL check, pinning, release-symbols). The Docker test stack stays (the kept suites need it). Moved, not waived: the web app CSP header assertion (web Playwright, `harness.spec.ts`) and the Dockerfile FROM-digest check (a no-Docker step of `supply-chain`).

**Waived 2026-12-02 (owner decision; reason: infrastructure behaviour is not our product logic).** Each id keeps at least one test unless stated. Text per row follows the proposal.

| Id | What lost its test | Waiver text |
|----|--------------------|-------------|
| RESTRICT-16 | Caddy default proxy, buffering off, raised body limit (edge suite, `check-caddyfile.sh`, `check-release-compose.sh`, `check-rig-bundle.sh`); FT-P-69 step 3 part | Caddy configuration is not product logic; verified by use on the rig (AZ-4448). |
| NFT-SEC-11 steps 1-2 (AC-54, RESTRICT-11, RESTRICT-16, RESTRICT-22) | TLS 1.3 only, ALPN h2, no h3, port 80 redirect | TLS version and redirect are Caddy's. AC-54 and RESTRICT-22 stay covered by FT-N-26 and NFT-SEC-12. |
| FT-P-05 step 3 (AC-40, RESTRICT-11) | 2 MiB block and 5 GiB through HTTP/2 over TLS 1.3, no 413 | The Caddy body limit is a Caddyfile line (see RESTRICT-16). The block protocol stays tested (FT-P-04, FT-N-38, Rust transfer tests). |
| FT-P-69 step 3 (AC-22, RESTRICT-13) | edge and doctor suite part of the install walk | RESTRICT-16 row above. AC-22 stays covered by IT-12-15 and AT-12-1; the 30-minute walk is MAN. |
| NFT-SEC-50 step 5 (AC-79) | no TCP to `api:8081` from consumer and Caddy, no Caddy handler for `/api/v1/worker-jobs` | Network exposure of port 8081 is Compose/Caddy configuration. Steps 1-4 stay (`suites/http_api` IT-11-9, Rust `worker/listeners.rs`, `registry/spa.rs`, `ops.rs`). |
| IT-11-9, AC-20, NFT-SEC-07 (AC-57 IP shown): forged `X-Forwarded-For` through Caddy | "Caddy replaces the header instead of appending" | Header replacement is a Caddyfile directive; the API's own logic stays covered by `middleware/client_ip.rs`; the doctor `proxy` check warns on an empty trusted-proxy list. |
| no id (AZ-4420) | web files compressed, `/api` never compressed | Caddyfile directive. |
| no id (realtime) | WebSocket upgrade route through Caddy | Proxy route config. The feature stays covered by Rust `pipeline_realtime.rs` and `web-live.spec.ts`. |
| AC-25 sandbox parts: NFT-SEC-29 steps 1-3 (`network_mode: none`, no secrets in env, no blob mount, connections fail), ST-10-1, RESTRICT-13, RESTRICT-28 | `st_isolation.rs`, `variants.rs`, `check-decoder-seccomp.sh` | Deployment sandbox flags are Docker's; no sandbox check stays (owner answer to the proposal's Q3). AC-25 stays covered by IT-10-2, IT-10-17 (`safe_open.rs`), ST-10-2/3/4, FT-N-07, NFT-SEC-28. |
| IT-10-15 (NFT-SEC-45 step 3) | ptrace and `process_vm_*` denied by seccomp | Kernel and seccomp behaviour; deployment sandbox flags are Docker's. |
| IT-10-12 (ST-10-2 part, NFT-RES-LIM-04) | clamp and kill of limits measured on containers | Container enforcement of limits. Clamp arithmetic stays in `src/limits.rs`, kills in `tests/video_kills.rs`. |
| IT-10-14, IT-10-16, IT-10-19 (AC-71, AC-25, NFT-SEC-45 steps 1, 2, 4, 5, NFT-RES-36) | "Docker restarts the runner" | Restart policy is Docker's. Host tests `tests/containment.rs`, `socket_loop.rs` stay; AC-71 stays covered (NFT-RES-36). |
| IT-10-20 NVENC part (AC-28, NFT-RES-LIM-09, FT-P-28) | container NVENC cases | GPU hardware tier. The no-GPU path stays covered by `tests/nvenc_probe.rs`. |
| RESTRICT-30, NFT-SEC-37 | `test-check-pinning.sh` (24 cases), `lint.sh` | The gate `check-pinning.sh` itself is the check. The Dockerfile FROM-digest check stays as a `supply-chain` step. |
| AC-63, NFT-SEC-35 | `test-audit-real.sh` | The gate `audit.sh` with `cargo audit/deny` is the check. `test-audit.sh` (date logic) stays: no waiver for the logic. |
| NFT-SEC-36 | `check-images.sh`, `scan_layers.py`, `check-decoder-image.sh` (users, labels, layers, tool listing) | Image content checks; signing is release workflow. |
| NFT-SEC-38 (secrets in layers half), FT-N-35 | `check-images.sh` layer scan, `check-context.sh`, `test-check-release-symbols*.sh` | Gitleaks and `.dockerignore` remain; `check-release-symbols.sh` stays as a gate and is itself the check for no test clock in release binaries. |
| AZ-4444, AZ-4447, AZ-4448 task ACs and the rig loopback exposure | compose files and rig bundle checks (`deploy/tests/*`) | Deployment config, verified on the rig (`mvp_exposure_review.md`, runbooks). |
| PT-01-1; PT-02-1, PT-02-3, PT-02-4; PT-03-1..4; PT-04-1..4; PT-05-1..4; PT-06-1..3; PT-07-1, PT-07-2, PT-07a-1; PT-08-1, PT-08-2 (PT-08-3 stays: `pipeline_media_streams.rs`, nightly `pipelines-large`); PT-09-1..3; PT-10-1..3; PT-12-1, PT-12-2; PT-16-4 (system: NFT-PERF-01..30, NFT-RES-LIM-01..09) | the 26 ignored Rust perf cases, 3 decoder, 5 consumer NOT-RUN cases, `transfer-perf.spec.ts` | Performance budgets measured only on reference hardware (REF-SRV, REF-CPU4); tests were `NOT-RUN(HW-REF)` since creation and never gave a PASS. Functional behaviour of each AC stays tested. `performance-tests.md` and `resource-limit-tests.md` are kept as the waived record. |

**Not waived (still covered):** NFT-SEC-11 step 4 (HSTS) and NFT-SEC-19 steps 2-3 (attachment and sandbox headers) by Rust `middleware/headers.rs`, `content/headers.rs`; IT-16-9 header half (the web app CSP) by the CSP assertion moved into web Playwright (`harness.spec.ts`); AZ-4023 AC-1..5 and IT-12-15 (doctor) by Rust `11_http_api/tests/it/doctor/mod.rs`, `doctor_command.rs`, `doctor_findings.rs`, `doctor_preflight.rs` and AT-12-1 (the one unique loss, "no known token in `doctor --json` of the real stack", is accepted); NFT-SEC-46 by `suites/operator_cli` ST-12-4; NFT-SEC-07 step 6 stays `NOT-RUN(NO-SERVICE)`.

**Owner answers to the proposal's borderline items:** Q1 doctor suite: delete. Q2/Q3 decoder container: delete the 33 cases and the sandbox smoke. Q4 perf tier: delete, budgets waived. Q5 `pipelines-large`: keep, nightly. Q6 sync-core real-stack: keep. Q7 CI-script tests: keep two. Q8: CSP assertion moved to web Playwright, FROM-digest check kept as a gate, rig loopback and secrets-in-layers checks deleted. Q9 `performance-tests.md`, `resource-limit-tests.md`: marked WAIVED, not deleted.

**Backlog items closed by this decision** (files removed from `_docs/02_tasks/backlog/`, one line each):
- `core-stack-large-cases-tier`: moves the 5 GiB edge case out of `core`; the edge suite is deleted.
- `e2e-proxy-inspection`: reads Caddy's disk and byte counters for the edge suite's AC-5 case; the suite is deleted.
- `test-stack-trusted-proxies`: wanted a case for Caddy as a trusted proxy in the test stack; proxy behaviour is not tested any more.
- `mvp-caddyfile-check-remaining-pins`: more assertions in `deploy/tests/check-caddyfile.sh`; the deploy checks are deleted.
- `tests-shared-perf-measurement-kit`: one helper for the perf measurements of the consumer and Rust perf cases; all of those cases are deleted.

**Backlog items kept** (subject is not a deleted infrastructure test):
- `decoder-suite-host-speed-cases`: kept, edited: the `it_watchdog` and `it_containment` bullets are removed (deleted cases); the S5 progress case, the probe bound and the host-test load flakes still apply to kept cases.
- `decoder-suite-reuse-test-image`: kept; `scripts/ci/decoder-suite.sh` stays and still runs the 41 kept decoder cases.
- `decoder-compile-only-whitelisted-decoders`: kept; a product spike on the ffmpeg build, not a test (its code list names `check-decoder-image.sh`, deleted; the spike does not need it).
- `test-suites-open-decision-convention`: kept; it covers the decoder suite and the sync-core real-stack suite, both still run.
- `e2e-hostile-class-decoder-restart-trigger`: kept, one-line note added: `it_watchdog.rs`, the H3 proof it names, is deleted.
- `release-compose-open-decisions`: not touched (volumes-init and seccomp are a deploy decision, not a test).
