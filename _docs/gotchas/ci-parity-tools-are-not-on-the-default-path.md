---
title: On zxstation, psql, bun and wasm-bindgen are not on the default PATH; set them up before the CI-parity legs
applies_when: running scripts/ci/rust-lint.sh (step 8 needs psql), src/web/ci/web-ci.sh, or any local pre-push check from _docs/04_deploy/ci_cd_pipeline.md
source: 2026-12-07, loop 1, cumulative review 167-170 commit point (lint failed with "psql not found", web with "bun is not on PATH")
---

The host has no PostgreSQL client. `scripts/ci/rust-lint.sh` step 8 (roles, migrations, the sqlx offline data check)
stops with `[ensure-db-roles] FAILED: psql not found`. Earlier sessions put three small wrappers in their scratchpad,
`pgbin/psql`, `pgbin/pg_dump` and `pgbin/pg_restore`, each one `docker exec`'ing the same tool inside the dev database
container `sunnycloud-pg18`. They map `127.0.0.1:57432` and `PGPORT=57432` to 5432 inside and pass the `PG*` variables
through:

```bash
#!/usr/bin/env bash
args=(); for a in "$@"; do args+=("${a//127.0.0.1:57432/127.0.0.1:5432}"); done
envs=(); while IFS='=' read -r k v; do [[ "$k" == PG* ]] || continue
  [[ "$k" == PGPORT && "$v" == 57432 ]] && v=5432; envs+=(-e "$k=$v"); done < <(env)
exec docker exec -i "${envs[@]}" sunnycloud-pg18 psql "${args[@]}"   # pg_dump / pg_restore alike
```

Put them in your own scratchpad (a session's scratchpad can be wiped) and prepend that folder to `PATH`. The server's
restore tests (`pipeline_db_restore`, in the vault leg and in coverage) look for `pg_dump` and `pg_restore` through
`SC_PG_TOOLS`: set it to the same folder, or they panic with "pg_dump cannot start".

`bun` lives in `~/.bun/bin`, and the `wasm-bindgen` CLI only in wasm-pack's cache
(`~/.cache/.wasm-pack/wasm-bindgen-<hash>/`). Prepend both to `PATH` for `web-ci.sh`.

`web-ci.sh` also needs `cargo-about` (licence notices), which the host does not have. The project installer puts the
pinned, checksum-verified binary in a folder of your choice:
`TOOLS_BIN=<scratchpad>/toolbin bash scripts/ci/install-tools.sh cargo-about`, then prepend that folder to `PATH`.

`web-ci.sh` also ends with `git diff --exit-code -- openapi src/lib/api/generated`. It compares the working tree with
the index, so stage a regenerated snapshot and client (`git add` those paths) before running it, or that step fails on
your own uncommitted change.

The browser step of `web-ci.sh` starts with `playwright install --with-deps chromium`, which asks for `sudo` and stops in a
session without a terminal. When the pinned Chromium is already in `~/.cache/ms-playwright` (compare with
`src/web/node_modules/playwright-core/browsers.json`), run the rest of the script from `bun run test:ui` on.

Run these legs one after another, never beside another cargo job of the same packages (FRICTION 2026-12-06).

With a server of your own (another session uses `sunnycloud-pg18`): give it `-c max_connections=400` (the whole suite in one run holds about 270) and start a new one for each job, with `DATABASE_URL` on its `postgres` database. The database tests refuse a server that holds any other database than the built-in ones and their own `sc_testdb_` and `sc_db_` ones.

The dev database container `sunnycloud-pg18` runs under the **rootless** Docker daemon, not the system one: plain `docker ps`
does not list it and `docker exec` says "No such container". Give the wrappers `DOCKER_HOST=unix:///run/user/1000/docker.sock`
(`exec env DOCKER_HOST=... docker exec ...`). Seen 2026-12-19.
`rust-lint.sh` step 8 runs `psql -f deploy/postgres/initdb.d/...sql`: a host path the container cannot see. The `psql` wrapper
must turn `-f <file>` into `-f /dev/stdin` and feed the file on stdin (`... psql "${args[@]}" < "$file"`).

The dev database (`sunnycloud-pg18`) has `max_connections=100`. A whole-workspace `cargo nextest run` (or
`check-coverage.sh`) with the default parallelism fails about 15–150 sync-feed and transfer tests with "sorry, too many
clients already" (some tests open 50 connections). Run with `-j 8`, then re-run only the failed tests with `-j 2`; a
failure that repeats there is real (2026-12-19, loop 4 and 5 merge gates).

A private gate server under the rootless daemon must set `PGDATA=/var/lib/postgresql/data` and mount a named volume at
`/var/lib/postgresql`, as `sunnycloud-pg18` does: with the image's default `PGDATA` it exits at once with
`mkdir: cannot create directory '/var/lib/postgresql/18': Permission denied`. Working form (2026-12-19, loop 9):
`docker run -d --name sunnycloud-pg18-<loop> -e POSTGRES_PASSWORD=dev -e PGDATA=/var/lib/postgresql/data -v sunnycloud-pg18-<loop>:/var/lib/postgresql -p 127.0.0.1:<port>:5432 postgres:18-trixie -c max_connections=400`.
