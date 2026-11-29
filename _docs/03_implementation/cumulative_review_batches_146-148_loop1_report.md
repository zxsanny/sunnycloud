# Cumulative Review, batches 146-148, loop 1

**Batches**: 146 (`ca09d30`: AZ-4021, AZ-4405), 147 (`19327e3`: AZ-3935, D16), 148 (`d2d64a5`: AZ-3950, AZ-3956, D18) | **Date**: 2026-11-29 | **Verdict**: PASS_WITH_WARNINGS (no Critical, High or Medium; 4 Low, all fixed or moved to backlog)

One read-only pass over all seven phases on the union of changed files, weighted to cross-task consistency and
architecture; findings checked by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Low | Performance | `deploy/compose/Caddyfile:66-74`, `spa.rs:55-76` | The web bundle is served uncompressed (and `wasm-opt` is off) | Backlog `web-bundle-compression` |
| 2 | Low | Maintainability | `_docs/04_deploy/acceptance.md:56`, `tests/e2e/server/web-server.ts:30` | Stand-in described with the MVP policy; Referrer-Policy "as in the Caddyfile" | Fixed wording |
| 3 | Low | Maintainability | `Caddyfile:68`, `test_edge_spa_csp.py:13` | `/files/...` called a client route (the router has `/folders/:id`) | Fixed comments; `check-caddyfile.sh` passes |
| 4 | Low | Maintainability | `tests/e2e/` vs `src/web/tests/e2e/` | Two Playwright projects without a stated owner | Backlog `one-playwright-project` |

## Checked and fine

- Caddy's raw-URI `/api` rule, the API's reserved paths (D16), the client router and the harness's route patterns agree on what is `/api`.
- The CSP copies are byte-identical (16 §5, E-26, the release Caddyfile, the check script, the edge suite, the stand-in); the harness reads the policy Caddy sends; `Caddyfile.mvp` differs (backlog `mvp-caddyfile-follows-release-hardening`).
- Caching and headers consistent through Caddy; `/api` attachments keep their sandbox CSP.
- The test stack matches `environment.md` for both profiles; the release Caddyfile is mounted unchanged.
- No generated artefact's input changed in the range; nothing reaches the live MVP (`src/web/dist` dated 2026-11-21).
- No new crate edge or cycle; no `unwrap()`/`expect()` in changed production Rust; files within the 500-line cap except `ci.yml` (594, pre-existing) and lockfiles.
