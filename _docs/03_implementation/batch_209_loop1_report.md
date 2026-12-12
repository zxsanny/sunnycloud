# Batch Report

**Batch**: 209
**Tasks**: AZ-4620_web_licences_page
**Date**: 2026-12-12
**Tracker**: AZ-4620 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4620_web_licences_page | Done | `src/web/scripts/notices.mjs` (new Vite plugin), `vite.config.ts`, `scripts/build-wasm.sh` (writes `wasm/pkg/rust-licences.txt`), `src/pages/LicencesPage.svelte` (new), `src/app/routes.ts`, `AuthLayout.svelte`, `AccountPage.svelte`, `src/lib/api/client.ts` (`getThirdPartyLicences`), `ci/web-ci.sh`, `.github/workflows/ci.yml` and `scripts/dev/mvp-web-deploy.sh` (cargo-about), `deploy/docker/api.Dockerfile` (wasm stage) | web suite 88 files / 1122 tests pass; lint, prettier, svelte-check clean; shellcheck clean | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 file in every production build | Pass | `vite build`: `third-party-licences.txt` 134,148 bytes, 57 entries; `check-notices.sh web` OK; svelte 5.57.3 and @fontsource-variable/manrope 5.3.0 listed with licence text. Image stage `web` of `api.Dockerfile` built: the same file in `dist/` (cargo-about ran offline in the wasm stage, 19 Rust entries) |
| AC-2 shown as text | Pass | `LicencesPage.test.ts`: a file with `<script>` and `<img onerror>` renders literally in one `<pre>`, no element created |
| AC-3 reachable signed out and signed in | Pass | signed-out visitor on `/login` follows the link through the real router to `/licences` with no redirect; the account page links to `/licences`; `routes.test.ts` lists `/licences` among public routes |
| AC-4 missing file | Pass | a 404 shows "The licence list could not be loaded" with Try again, which then loads it |

The page calls the file through the API facade (`api.getThirdPartyLicences`): the lint rule forbids `fetch` outside
`$lib/api`. 3 of the 38 npm packages ship no licence file; their entry names the declared licence instead.
