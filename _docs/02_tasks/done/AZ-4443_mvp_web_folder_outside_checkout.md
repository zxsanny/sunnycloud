# The MVP serves a copied web folder, not the checkout's build output

**Task**: AZ-4443_mvp_web_folder_outside_checkout
**Name**: The MVP serves a copied web folder, not the checkout's build output
**Description**: The MVP serves a copied web folder, not the checkout's build output
**Complexity**: 3 points
**Dependencies**: AZ-4442
**Component**: deploy (MVP edge)
**Tracker**: AZ-4443
**Epic**: AZ-3621
**Ref**: backlog `mvp-web-folder-outside-checkout`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `mvp-web-folder-outside-checkout`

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

## Operator OK (2026-12-02)
The operator answered "yes ok on all" to the open approvals: the live MVP edge may be reloaded (`Caddyfile.mvp`) and restarted once with the new web mount. The parent does both after the checks, once, in the runbook's order; a worker never touches the live stack.

