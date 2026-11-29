# Code Review Report

**Batch**: 147, AZ-3935 (API serves the web bundle, image web stage, D16) | **Date**: 2026-11-29 | **Verdict**: PASS_WITH_WARNINGS (3 Medium, 7 Low; all fixed in one round)

One read-only agent pass, each finding checked against the code.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Medium | Security | `api.Dockerfile:14-18`, `build-wasm.sh:21` | wasm-pack fetched the wasm-bindgen CLI and wasm-opt with no checksum | Fixed: wasm-bindgen 0.2.130 SHA-pinned in `install-tools.sh`, `--mode no-install`, `wasm-opt = false` (+33 % `.wasm`). Escalation category; applied because it only tightens the supply chain |
| 2 | Medium | Performance/Bug | `serve/web.rs:101-103` | The 64 MiB cap was checked after reading a file | Fixed: size checked first; sparse-file test |
| 3 | Medium | Performance | `spa.rs:47-63` | Every bundle answer was `no-store` | Fixed: hashed assets immutable for a year, index and fallback `no-cache`, API `no-store`; tests |
| 4 | Low | Security | `Caddyfile` `@api` vs `mount.rs` | Predicted Caddy/API disagreement on `/%61pi/v1/x\|` | Checked: both take it as `/api` (404 problem without the SPA policy); a case pins it |
| 5 | Low | Spec-Gap | 12 `description.md:91`, `operator_command_surface.md:47`, 11 `tests.md:115`, 11 `description.md:119`, `mvp_roadmap.md:33` | Docs not updated | Fixed |
| 6 | Low | Maintainability | `web.rs:176-182` | Duplicate `refusal` helper | Fixed |
| 7 | Low | Performance | `start.rs:60` | Blocking reads in async start | Fixed: `spawn_blocking` |
| 8 | Low | Maintainability | `start.rs:61-64` | Thin start log | Fixed: path, count, bytes; WARN for an absent non-default folder (a raw `tracing` message, as the janitor engine does: the schema has no path field; the path is the operator's own setting) |
| 9 | Low | Bug | `check-images.sh:46-48` | Container left behind on failure | Fixed for the api and worker checks |
| 10 | Low | Spec-Gap | `test_edge_spa_csp.py:36-52`, `web.rs` tests | No media-type or `nosniff` check; no unreadable-file test | Fixed |

## Checked and fine

- Loader: links refused without following; URL keys only from normal path components; exact-key lookups, no traversal; absent folder `Ok(None)`; refusal exit 2 like the other start refusals.
- Media types right for everything Vite emits; `nosniff`, HSTS and Referrer-Policy on fallback answers.
- Reserved paths: raw path, case-sensitive, whole segments; Caddy's raw-URI `^/api([/?]|$)` agrees on every probed path.
- Dockerfile: bases pinned by digest; `--frozen-lockfile`; no secrets in layers; runtime distroless `nonroot` 10001 with a root-owned, world-readable bundle.
- Drift gate uses the same document function as `sunnycloud openapi`; the 426 text renders as text; no `{@html}`, `document.cookie` or `innerHTML` in `src/web/src`.
