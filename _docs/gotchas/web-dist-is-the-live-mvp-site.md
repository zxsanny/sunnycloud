---
title: src/web/dist is no longer the live MVP site (since AZ-4443); a build in the checkout does not touch drive.zxsanny.com, but only once the MVP edge runs with the new mount
applies_when: building the web app, running src/web/ci/web-ci.sh, or a worker checks the web bundle in this checkout
source: 2026-11-29, batch 147 (AZ-3935); changed 2026-12-02, batch 158 (AZ-4443)
---

Before AZ-4443, `compose.mvp.yml` bind-mounted `src/web/dist` of the checkout into the MVP's Caddy at `/srv/web`, so any
`bun run build` here, and `src/web/ci/web-ci.sh`, replaced the live site's files at once.

Now the site is `/develop/zxsanny/sunnycloud-data/web/current`, a copy published by `scripts/dev/mvp-web-deploy.sh`
(runbook, "Web deploy"); `web-ci.sh` builds into a temporary folder; `bun run build` in the checkout leaves the live site
unchanged. The move was made on zxstation on 2026-12-02 (the live build was published with `mvp-web-deploy.sh --from src/web/dist`,
then Caddy was recreated once with the new mount): since then `src/web/dist` is an ordinary build folder there. On a host that
has not made the move keep the old rule: check a bundle with
`node node_modules/vite/bin/vite.js build --outDir <scratch> --emptyOutDir` and never `bun run build` here.
A real web deploy is `scripts/dev/mvp-web-deploy.sh`, an operator step.
