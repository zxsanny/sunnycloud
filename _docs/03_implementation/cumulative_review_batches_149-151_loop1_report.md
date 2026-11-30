# Cumulative Review, batches 149-151, loop 1

**Batches**: 149 (`712d1a2`: AZ-3936, AZ-3937, AZ-3938), 150 (`2d88604`: AZ-3939, AZ-3945), 151 (`d0160fa`: AZ-3947,
AZ-3948, AZ-4023) | **Excluded**: `e0c26a6`, `9062ea8`, `ff1839d`, `d073345` (a separate security-audit session in
the same range) | **Date**: 2026-11-30 | **Verdict**: PASS_WITH_WARNINGS (no Critical or High; 1 Medium, 11 Low, all
fixed or moved to backlog)

One read-only pass over all seven phases on the files the three batch commits changed, weighted to cross-task
consistency and architecture, by an independent agent; findings checked by the parent. Each batch review's fixes were
re-read and hold.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Medium | Bug | `src/web/src/lib/files/folder.svelte.ts:8-14, :152` | The client's "folders first" order is not the server's paging order (`name_key`, code points): a new file sorting before a folder at the end of the loaded rows stayed hidden until a reload | Fixed (see the commit's fix list) |
| 2 | Low | Bug | `folder.svelte.ts:201-202` | Rename/move applied the PATCH answer over a newer pushed Change | Fixed |
| 3 | Low | Bug | `lib/transfer/selections.svelte.ts:215-221` | A thrown folder creation left every selection waiting | Fixed |
| 4 | Low | Maintainability | the new Playwright specs | Copied helpers (`storageDump`, `asSubject`, fresh folders, listing readers); `signInLine` mirrored the code | Moved into `tests/e2e/harness/`; fixed expectations |
| 5 | Low | Maintainability | `src/web/vite.config.ts:18` | Build flag in the runtime `SUNNYCLOUD_*` namespace | Renamed `WEB_VAULT_PAGE` |
| 6 | Low | Spec-Gap | `contracts/16_web_app/transfer_service.md` Shape | Shape behind the code | Fixed, 1.1.1 (docs only) |
| 7 | Low | Spec-Gap | `AZ-3954_web_vault_page.md:17,160` | Still claims 1.1.0 for the vault context | Fixed |
| 8 | Low | Maintainability | 16 description, tests.md, E-26 epic | Thumbnail polling text left | Fixed |
| 9 | Low | Maintainability | `module-layout.md:111`, 11 and 12 descriptions | 11's doctor types and the 12 doctor list missing | Fixed |
| 10 | Low | Maintainability | `tests/compose.test.yml:405` vs the release layout | A release install without hairpin NAT fails `public_url` | Backlog `release-public-url-resolves-to-caddy` |
| 11 | Low | Maintainability | MVP runbook note, backlog item | Said the MVP sets no trusted proxies; it does (`mvp.env`, name checked) | Fixed: only the staging-certificate `public_url` Fail remains expected |
| 12 | Low | Performance | `tests/vault.test.ts`, `tests/bundle.test.ts` | A duplicate production build; the flag not cleared | Fixed (shared build helper) |

## Tests of the fixes

Web unit: 80 files, 1,027 PASS; svelte-check 953 files, 0 errors; eslint clean; prettier clean outside the stray cache.
Browser profile `web`: the first two attempts (13:36 and 13:39 UTC) stopped at the image build (the host's Docker
store, gotcha `containerd-can-start-before-develop-is-mounted.md`, second cause); after the repair (14:10 UTC) the full
run rebuilt every image: 155 PASS, 2 NOT-RUN (FT-P-79 step 3), 2 FAIL, both AC-5 of `account.spec.ts` from the
harness refactor (`signInLine` refused a never-signed-in identity), fixed; `account.spec.ts` alone then 12/12 PASS.

## Left open

- After finding 2: a newer pushed Change that moved a node away removes its row; an older PATCH answer for a rename of
  that node, arriving later, can insert it again, because the store keeps no feed position for removed rows. Backlog
  `folder-store-removed-row-seq`.

## Checked and fine

- `last_login_at` end to end; sign-out cookie expiry vs the surface doc; `patchNode` vs the OpenAPI schema.
- Paging token, selection and refusals by node id; transfer service 1.1.0 vs the page and the panel; thumbnails pushed
  only (REST on first load and reconnect catch-up), no timer or visibility polling.
- Doctor checks: no `unwrap`/`expect` in production, typed findings, bounded timeouts, no secret, D19 route.
- Test stack vs release layout (subnet, trusted proxy, `SSL_CERT_DIR` on the api only); the vault flag build-time only.
- No new crate cycle; pages import only `$lib/*` facades; no non-exempt file over 500 lines; no fixed sleeps.
