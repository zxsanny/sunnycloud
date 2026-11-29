# Code Review Report

**Batch**: 148, AZ-3950 (web harness), AZ-3956 (design system gaps) | **Date**: 2026-11-29 | **Verdict**: PASS_WITH_WARNINGS after one fix round per worker (FAIL before, on one High Spec-Gap)

One read-only agent pass over both tasks, each finding checked against the files.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | High | Spec-Gap | `src/web/tests/e2e/` | AZ-3956's browser cases (AC-2, 3, 4, 6, 7, 8) neither built nor recorded | Fixed: `design.spec.ts`, `design-shell.spec.ts`, all PASS in Chromium and Firefox |
| 2 | Medium | Bug | `lib/ui/dialog.ts:75-77`, `AppShell.svelte:105-140` | Drawer stays open after a resize; a second modal throws | Fixed: closes past 768 px; dialog stack, no throw |
| 3 | Medium | Bug (a11y) | `dialog.ts:107`, `Modal.svelte:23`, `Lightbox.svelte:19` | Focus escapes after a scrim click | Fixed: document keydown and focusin guard |
| 4 | Medium | Bug | `harness/heap.ts:265-298` | Firefox GC races a sampler tick | Fixed: one report at a time |
| 5 | Medium | Bug | `harness/fixtures.ts:98`, `accounts.ts`, `globalTeardown.ts` | A failed sign-in left its account | Fixed: purge on failure and in global teardown |
| 6 | Medium | Spec-Gap | `safari/run-safari.mjs:308-313` | Safari series did not check the fall back | Fixed |
| 7 | Low | Bug | `harness.spec.ts:185-197` | Vacuous download check | Fixed: bytes compared |
| 8 | Low | Bug | `harness/collectors.ts:131-148` | CDP event order | Fixed: joined by `requestId` |
| 9 | Low | Maintainability | `tests/contrast.test.ts:99-105` | `it.fails` passes on any throw | Fixed: measured ratios pinned, D17 named |
| 10 | Low | Spec-Gap | AZ-3950 AC-1 | No negative half | Fixed: Caddy-down self-test in every web run |
| 11 | Low | Security/Docs | `playwright.config.ts:17-24` | SPKI pin overstated as "never bypassed" | Fixed wording |
| 12 | Low | Spec-Gap | `harness/faults.ts:66-76` | Route faults instead of a proxy; wording | Decision D18; wording fixed |
| 13 | Low | Bug | `lib/session/session.svelte.ts:18-36` | Stale read after sign-out | Fixed: generation counter |
| 14 | Low | Bug | `safari/run-safari.mjs` | Driver start and cleanup failures | Fixed |
| 15 | Low | Bug | `web-errors.spec.ts:258` | 429 countdown timing | Fixed: 1 to 7 s |

## Checked and fine

- No `ignoreHTTPSErrors` or `--disable-web-security`; the `browsers` container is hardened and pinned; the ctl token is a compose secret.
- Safari can never report PASS off a Mac (`results.mjs`, unit tests).
- Probe pages and collectors are served by test routes and never shipped; fixture components are not imported by app code.
- AC-2's dropped response is proved against the server's own listing.
- The admin group comes from the server's role; admin pages get 403 from the server.
- Inline `style=` widths removed (CSP `style-src 'self'`); new lint rule and bundle scan with seeded cases.
- No changed file over 500 lines.
