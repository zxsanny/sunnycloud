---
title: src/web/dist is the folder the live MVP serves; never run `bun run build` (or web-ci.sh) in the checkout unless you mean to redeploy drive.zxsanny.com
applies_when: building the web app, running src/web/ci/web-ci.sh, or a worker checks the web bundle in this checkout
source: 2026-11-29, batch 147 (AZ-3935)
---

`deploy/compose/compose.mvp.yml:65` bind-mounts `${WEB_DIST:-../../src/web/dist}` into the MVP's Caddy at `/srv/web`, and
`scripts/dev/mvp-up.sh:54-58` sets `WEB_DIST` to `src/web/dist` of this checkout (the placeholder only when it has no
build). `secrets-dev/mvp.env` sets no `WEB_DIST`. So a `bun run build` here, and `src/web/ci/web-ci.sh`, which runs it,
replace the live site's files at once, with whatever is in the working tree.

Check a bundle with `node node_modules/vite/bin/vite.js build --outDir <scratch> --emptyOutDir` (as `src/web/tests/bundle.test.ts`
does) into a gitignored folder such as `src/target/<name>/dist-check`, and run the other steps of `web-ci.sh` one by one.
A real MVP web deploy is an operator step (`_docs/04_deploy/mvp_runbook.md`).
