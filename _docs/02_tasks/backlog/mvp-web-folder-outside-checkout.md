---
kind: queue-item
order: 400
source: found in batch 147 (CI-parity near miss)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on: operator OK for the next MVP restart
created: 2026-11-29
scanned:
---
# The MVP serves a copied web folder, not the checkout's build output

## Problem
`scripts/dev/mvp-up.sh:54-58` points the live MVP's Caddy (`compose.mvp.yml:65`, `/srv/web`) at `src/web/dist` of this
checkout. Any `bun run build` in the checkout, including `src/web/ci/web-ci.sh` (the CI `web` job's script), replaces
drive.zxsanny.com's web app at once with whatever the working tree holds (gotcha `web-dist-is-the-live-mvp-site.md`).

## Outcome
`mvp-up.sh` (or an explicit `mvp-web-deploy.sh`) copies a build into a folder outside the checkout (for example under
the MVP's data root) and mounts that; a web deploy is a deliberate step in the runbook; `web-ci.sh` builds into a
temporary folder so a local run never writes `src/web/dist`.

## Code sections
`scripts/dev/mvp-up.sh`, `scripts/dev/mvp-lib.sh`, `deploy/compose/compose.mvp.yml`, `src/web/ci/web-ci.sh`,
`_docs/04_deploy/mvp_runbook.md`.

## Acceptance checks
After the change, `bun run build` in the checkout leaves the live site unchanged; the runbook's web deploy step updates it.

## Needs
The operator's OK to restart the MVP edge once with the new mount.

## Constraints
Never restart `sunnycloud-mvp-*` without that OK.
