# Release of the Word and Excel editors (`2882713e`)

The owner asked for it on 2026-12-26 ("Release the editors now"). For a session on zxstation, in its sunnycloud checkout. It releases
commit `2882713e828470660415c61582fb7180f1cf9832` (branch `hotfix/office-editors`) only, never `dev`, which waits for the updated phone
app (D73). It is the live version `c3c7b101ac86ed331f8481236882723831336b95` plus loops 28 and 29, with no migration.

Rules: change no source, switch no branch, print no secret, never `docker compose down -v` or `docker volume rm`, never build on rig
(small UPS), delete nothing on rig to get past a check. Watch long steps every 30 seconds.

1. `git fetch origin`; `origin/hotfix/office-editors` is exactly that commit. On rig `shared/current` and `shared/last-good` are both
   `c3c7b101...`. Anything else: stop and report.
2. Build as `rig_runbook.md`, "Build on zxstation": `git archive` of the commit into a new empty folder below `src/target/`,
   `RIG_TAG=2882713e8284`, the other `RIG_*` values as `upload()` of `rig-deploy.sh` sets them, then build `api`.
3. The worker and the decoder are expected to be unchanged. Confirm it with `git diff --stat c3c7b101 2882713e` on what their images are
   built from, `src/Cargo.lock` included. Unchanged: tag rig's `sunnycloud-worker:c3c7b101ac86` and `sunnycloud-decoder:c3c7b101ac86` as
   `:2882713e8284`. Changed: build that one on zxstation too. All three images must be on rig under the new tag before the deploy;
   otherwise the script starts a build there.
4. `docker save`, `docker load` on rig over ssh, compare the layers on both sides.
5. `upsc eaton ups.load` on rig is below 80. Fresh `pg_dump -Fc` of the live database to
   `/azaion/sunnycloud/backups/db-before-2882713e-<UTC>.dump` (0600), read back with `pg_restore --list`. No good dump, no deploy.
6. `deploy/rig/rig-deploy.sh deploy 2882713e828470660415c61582fb7180f1cf9832`.
7. Not healthy or a probe fails: `rig-deploy.sh rollback`, confirm the old version is healthy, report.
8. Check `rig-deploy.sh status`, `doctor`, the office service, the public page and `/api/v1/server-info`, and the api and office logs for
   a few minutes. Opening a Word and an Excel file signed in is the owner's check.

Report the result, the times (UTC), the image ids, the dump's path and size, and what was not checked.
