# Batch 147, loop 1: AZ-3935

**Batch**: 147
**Tasks**: AZ-3935_spa_scaffold
**Date**: 2026-11-29
**Tracker**: AZ-3935 → In Testing after the commit (read back)
**Last cumulative review**: batches 143-145 (the next is due after batch 148)

One worker, starting with a gap analysis: the MVP had already built most of the scaffold (routes, the generated client
and wrapper, error mapping, notice area, bundle scan, lint rules, the CI `web` job). This batch adds the release side:
the API serves the bundle from the api image. Two fix rounds: the listener conflict (decision D16) and the review.

## Gap table (from the worker)

| AC / Scope | Existed | Built now | NOT-RUN |
|---|---|---|---|
| Routes | `src/web/src/app/routes.ts`, `Router.test.ts:21` | `/vault` placeholder, `routes.test.ts` | |
| `ApiClient` and wrapper | `lib/api/client.ts:55-120`, `client.test.ts` | | |
| Start-up reads | `limits.ts`, `session.svelte.ts` | `limits.test.ts` (AC-7) | |
| Error mapping | `handleApiError.ts`, `NoticeArea.test.ts` | 426 notice with the server's text | |
| Build checks, lint, CI `web` | `tests/bundle.test.ts`, `tests/lint-rules.test.ts`, `ci/web-ci.sh` | server-document drift (`scripts/openapi-drift.mjs`) | |
| Web stage of the api image | none | `wasm` and `web` stages in `api.Dockerfile` | |
| API serves the bundle | `spa.rs`, `with_spa` (never called) | key `web_root`, `serve/web.rs`, mounted in `start.rs` | |
| AC-1, AC-3, AC-4, AC-5 | unit level | | browser legs (AZ-3950) |
| AC-2, AC-6, AC-7, AC-8 | unit level | AC-7 cases | |
| AC-9 | edge case had a NOT-RUN guard | guard removed; header half PASS through the release Caddyfile | browser half (AZ-3950) |
| AC-10 | not-found page | drift half; deep paths get the index through Caddy | reload half (AZ-3950) |

## What was built

- `web_root` (default `/usr/share/sunnycloud/web`): `serve` loads the bundle into memory at start
  (`src/server/src/serve/web.rs`, in `spawn_blocking`): a relative path, a non-folder, no `index.html`, a link, more
  than 64 MiB (checked by size before reading) or an unreadable file refuse the start (`web_root_refused`); an absent
  folder keeps today's behaviour (the MVP host-process API is unchanged); the start log names the path, file count and
  bytes, and warns when a non-default folder is absent.
- Caching: content-hashed `/assets/*` `public, max-age=31536000, immutable`; the index, the fallback and unhashed files
  `no-cache`; API answers keep `no-store` (a default the owner may revisit, 16 description §2a).
- Decision D16 (safe to accept unread, `_docs/02_task_plans/az-3935-spa-scaffold/decisions.md`): the public fallback
  answers the 404 problem for `/healthz`, `/readyz`, `/metrics`, `/test/**`, `/internal/**`, so IT-11-9 and FT-N-35 hold.
- api image: `wasm` stage (wasm-pack and wasm-bindgen 0.2.130, SHA-pinned in `install-tools.sh`, `--mode no-install`,
  `wasm-opt = false` until binaryen is pinned), `web` stage (pinned bun, `--frozen-lockfile`, `chmod -R a+rX,go-w`);
  `check-images.sh` checks the bundle is present and world-readable; release api 91.5 MB, api-test 91.7 MB (< 100 MB).

## Code Review Verdict

`reviews/batch_147_loop1_review.md`: PASS_WITH_WARNINGS (3 Medium, 7 Low), all fixed in one round.

## Test Suite

- CI-parity on the worker tree: `rust-lint.sh` all 9 steps PASS; whole workspace under llvm-cov nextest 4,494 of 4,494
  PASS; coverage 88.62 % overall, all 16 critical paths at or above their floors; supply-chain quick checks and
  `check-caddyfile.sh` PASS; vault, test-clock and http-api test-clock legs PASS. The web steps of `web-ci.sh` run one by
  one with the build in a scratch `--outDir` (never `src/web/dist`, the live MVP site): see the final-tree line.
- Worker runs after the fix rounds: `sunnycloud-server` + `sunnycloud-http-api` nextest 875 PASS; web lint, typecheck
  (849 files), vitest 700 PASS; images and `check-images.sh` PASS; core stack `suites/edge selftests` 94 PASS, 3 NOT-RUN
  (as before); `http_api`, `share_links`, `sign_in` 36/36 (IT-11-9's two cases included).
- Final tree: `rust-lint.sh` PASS; the web steps of `web-ci.sh` one by one (lint, typecheck, vitest 700, a scratch
  `--outDir` build, the server-document drift and the generated-client check) PASS; supply-chain quick checks,
  `check-caddyfile.sh`, `scripts/ci/tests/run-script-tests.sh` PASS; `sunnycloud-server` + `sunnycloud-http-api` +
  `sc_config` nextest 946 PASS. `src/web/dist` (the live MVP site) untouched. `src/Cargo.lock`, `src/web/bun.lock` unchanged.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The surface row (fallback for every non-`/api` GET) contradicted IT-11-9 / FT-N-35 | 11 | Decision D16, applied | clear |
| 2 | `src/web/ci/web-ci.sh` runs `bun run build` into `src/web/dist`, which the live MVP serves | — | Gotcha `web-dist-is-the-live-mvp-site.md`; backlog `mvp-web-folder-outside-checkout`; friction note | clear |
| 3 | The web bundle sends `web/0.1.0` from `package.json`, not the release version | AC-64 | Backlog `web-client-version-from-release` | clear |
| 4 | `deploy/tests/lint.sh` fails on the decoder Dockerfile's `FROM ${TEST_STUBS_BASE}` (pre-existing) | — | Backlog `deploy-lint-decoder-dockerfile-arg-base` | clear |
| 5 | Vite copies the checkout's 0660 `public/` files into the bundle | — | `chmod` in the web stage; gotcha extended | clear |
| 6 | `wasm-opt` is off until binaryen is pinned (+33 % `.wasm`) | — | Recorded in AZ-3935 status | clear |
| 7 | The browser legs need the web harness | AZ-3935 AC-1,3,4,5,9,10 | Leftover `2026-11-29_az-3935-not-run-legs.md`; carried into AZ-3950 | clear |
| 8 | The reset budget fails under shared-host disk load (share_links flaky once) | tests/run.sh | Existing backlog `test-suites-open-decision-convention` (reset budget) | clear |

## Commit

`[AZ-3935] API serves the web bundle; image web stage; D16 fallback`. Body: one line + `Loop: 1`.

## Next

Batch 148: AZ-3950 (Playwright web harness behind the release Caddyfile) and AZ-3956 (design tokens and components),
then the cumulative review of batches 146-148. AZ-4403 waits for D15.
