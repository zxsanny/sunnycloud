# `/vault` placeholder behind the build flag

**Task**: AZ-3948_vault_placeholder
**Name**: Vault placeholder route
**Description**: In v1.0 builds the `/vault` route shows "not available in this version" and the bundle contains no vault code; a build-time flag hands the route to the v1.2 vault page
**Complexity**: 1 point
**Dependencies**: AZ-3935_spa_scaffold, AZ-3956_design_tokens_components, AZ-3950_playwright_web_harness
**Component**: 16 web_app (Svelte SPA)
**Tracker**: AZ-3948
**Epic**: AZ-3632 (E-26)
**Ref**: E-26/c18

## Problem

The vault ships in v1.2 (ADR-007, ADR-016). A v1.0 deployment must expose no vault surface (FT-P-73), and no vault code may reach v1.0 users, yet the route needs a stable place for the v1.2 page.

## Outcome

- v1.0 builds: `/vault` shows "not available in this version"; no vault navigation, control, WASM or chunk exists.
- A build-time flag (off for v1.0 and v1.1 release builds) switches the route to E-26/n01.

## Scope

### Included
- The placeholder page, the build flag and a build-output check for vault chunks.

### Excluded
- The vault page itself (E-26/n01).

## Acceptance Criteria

**AC-1: Placeholder in v1.0 (IT-16-19, FT-P-73 step 2)**
Given a v1.0 release build
When `/vault` is opened and the app's navigation and menus are inspected
Then the page shows "not available in this version" and no vault navigation item or create control exists anywhere

**AC-2: No vault code in v1.0 (IT-16-19)**
Given the v1.0 build output
When its files are listed and the check runs
Then no vault WASM and no vault chunk exist, and a seeded vault import into a v1.0 build makes the check fail

**AC-3: Build-time flag only**
Given a build with the flag on
When `/vault` is opened
Then the route renders the vault page; no runtime setting, query parameter or stored preference can turn the flag on in a build made without it

## Non-Functional Requirements

None beyond the criteria.

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2 | Build-output check with a seeded vault import | Check fails |
| AC-3 | Route table with the flag off and on | Placeholder off; vault page on |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2 | v1.0 release build on the test stack | IT-16-19; FT-P-73 step 2 | Placeholder; no vault chunk | AC-13 |

## Constraints

- No vault code ships in v1.0 (16 §5, FT-P-73).

## Risks & Mitigation

**Risk 1: Shared code pulls vault modules in**
- *Risk*: a shared import drags vault code into the v1.0 bundle.
- *Mitigation*: AC-2 build-output check in CI.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| None | — | — | — |

## Status (batch 151, 2026-11-30)

Batch 147 (AZ-3935) had already built the placeholder page and its route; this batch adds the build-time switch and
the build-output check.

| AC / scope item | Existed before | Built in batch 151 | Test |
|---|---|---|---|
| Placeholder page "not available in this version" | `src/web/src/pages/VaultPage.svelte`, route `src/web/src/app/routes.ts:21`, `src/app/routes.test.ts` "shows the v1.0 vault placeholder" | comment updated | `tests/vault.test.ts` (render, AC-1); `tests/e2e/vault.spec.ts` |
| Build flag | none | `SUNNYCLOUD_WEB_VAULT` (unset or `0` = off, `1` = on, anything else stops the build) chooses the module of the alias `$vault-page` in `src/web/vite.config.ts`; `routes.ts` imports the route's page from it; type in `src/env.d.ts`; v1.2 entry `src/pages/VaultPageV12.svelte` (marked `data-vault-page`; E-26/n01 builds the page) | `tests/vault.test.ts` |
| AC-1 no vault navigation or create control | no vault item in `src/pages/shell/nav.ts` | browser leg | `tests/e2e/vault.spec.ts`: files page, row menu, account menu, account page, 375 px drawer, then `/vault`; no vault fetch |
| AC-2 no vault chunk or WASM; seeded import fails the check | `tests/bundle.test.ts` checked only the sync-core WASM | `vaultFindings` in `tests/vault.test.ts` over a real v1.0 build (file names with "vault", files carrying `data-vault-page` / `vault_core` / `vault-core`, WASM binaries included) | v1.0 build clean; the same source with the vault page imported (switch on) fails; a seeded vault WASM and vault-core glue fail |
| AC-3 build-time only | none | the off build never has the vault page in its module graph, so nothing at run time can reach it | real build with the switch on contains the vault page and no placeholder; query parameters, a stored preference and the variable set at run time keep the placeholder |

Release builds stay off without change: `deploy/docker/api.Dockerfile` runs `bun run build` with no
`SUNNYCLOUD_WEB_VAULT`. The browser leg runs on the web harness (AZ-3950) against the api image's bundle.
