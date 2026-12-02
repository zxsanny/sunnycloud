# Code Review Report

**Batch**: 156 (AZ-4431, AZ-4432, AZ-4433, AZ-4434, AZ-4435) | **Date**: 2026-12-02 | **Verdict**: PASS_WITH_WARNINGS (1 Medium, 6 Low); the Medium and two Low fixed

Full mode, one read-only pass by an independent agent (no build or test run by it); findings checked by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| F1 | Medium | Bug | `src/web/src/lib/files/folder.svelte.ts` (`DELETED_HERE = +Infinity`) | The delete marker hid the node from every later answer, so a node id brought back by another device (revive-on-edit, restore) stayed out of the folder until reopened | Fixed: the marker keeps the held row's `seq` and a `deleted` flag; only a PATCH answer for such a node is stale (`leftAfter(node, answer)`); a pushed Change or a reload with a higher `seq` lists it again. Tests `the same node id brought back after this client deleted it` (frame and reload) |
| F2 | Low | Spec-gap | `src/decoder/src/config.rs` (`check_limits`), `watchdog.rs` (`FAR`) | The spec's "remove `check_limits` and `deadline()`/`FAR`" was not done | Kept on purpose: `check_limits` is a zero floor on keys with no table range (floors bind in production only), and `FAR` is reachable from a hand-built `LoopConfig` (public, tested with `Duration::MAX`). To retire `check_limits`, add `.range("1", max)` rows (separate task, backlog `decoder-limit-keys-table-ranges`) |
| F3 | Low | Maintainability | `01_identity/src/config.rs:164-253` | The PROVIDERS table is heavier than the code it replaced; an entry without ClientId/ClientSecret roles builds an empty provider | Accepted (AC met, tested) |
| F4 | Low | Bug | `src/web/scripts/version.mjs` | `1.2.3-rc.1` and `1.0.0+build` passed silently; `^v` refused any name starting with v (`vite-fix`) | Fixed: release-looking is `^v?\d+\.\d+`, except `0.0.0-ci` and `0.0.0-dev`; tests for both edges |
| F5 | Low | Docs | `06_sharing/src/config.rs:49`, `05_sync_feed/src/config.rs:31`, backlog `mvp-caddyfile-follows-release-hardening` | Stale statements about production-only binding and the MVP CSP | Fixed |
| F6 | Low | Test seam | `src/web/src/lib/files/index.ts` | `removalMemorySizeForTests` is exported from the barrel (the lint rule allows only the barrel) | Accepted |
| F7 | Low | Test | `deploy/tests/check-caddyfile.sh` | `check_csp_copy` had no seeded-failure path in the tree | Accepted: the worker showed it fail in a scratch copy (csp.txt changed, both copies FAIL, then one by one) |

## Checked and fine

- Callers of the removed ceiling code (worker, decoder runner, identity serve path) all load through `sc_config`; a value above a ceiling is `OutOfRange` in development, test and production (`bind.rs`); the floor stays production-only.
- `session_cache_ttl` range 0s..3s: default 2s; no compose file or example sets a value above it.
- `object-src 'none'` on the MVP edge: the web app has no `<object>`, `<embed>` or `<iframe>`; PDF, HTML and SVG are download-only; before it `object-src` fell back to `default-src 'self'`.
- Batch 152 folder-store findings F2, F5, F6 still hold; one cap covers the memory.
- Files within 500 lines; no dead code left from the removed checks.
