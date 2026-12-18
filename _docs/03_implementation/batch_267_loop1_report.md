# Batch Report

**Batch**: 267
**Tasks**: AZ-4517_data_server_account_and_install (part 2: install)
**Date**: 2026-12-18
**Tracker**: In Testing after this batch
**Last cumulative review**: batches 262-264 (next: 265-267)

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Image | `deploy/docker/api.Dockerfile` (target `data-server`) | The release binary on the main database's pinned `postgres:18-trixie`, user `postgres`, `data-server run`; the api image stays the default target |
| Compose | `deploy/data-server/compose.yml` | One service; bind mounts never created (an unmounted disk stops the start); no capabilities, no new privileges; 60 s stop grace |
| Unit | `deploy/data-server/sunnycloud-data-server.service` | systemd user unit under lingering: start at boot without a login, only while the file disk is a mount point; restart on failure except exit 2 and 3 |
| Script | `deploy/data-server/data-server.sh` | `install SHA VERSION` (account, subordinate ids, rootless engine, questions, folder refusals, join code hand-over, image built by the account's engine, unit, join wait, check), `update`, `check`, `uninstall` (keeps data) |
| Docs | `_docs/04_deploy/data_server_install.md`, `deployment_procedures.md` | Root steps of D10, install, day to day, the manual AC checks |

## Verification

- `bash -n` and `shellcheck` clean; `docker compose config` resolves.
- The `data-server` target builds (`docker buildx build --target data-server`), runs as uid 999 with `postgres`, `pg_basebackup` and `pg_dump` in `data_server_pg_bin`, and `data-server check` answers with the configuration check.
- No automated test of the scripts (owner's testing direction: no infrastructure tests).

## AC status of AZ-4517

| AC | Status |
|----|--------|
| AC-1 to AC-6 | Built; the manual checks of `data_server_install.md` §4 wait for the D10 root steps on zxstation (NOT-RUN) |
| AC-5 | Also covered by batch 266's tests |
