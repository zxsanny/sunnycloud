---
title: Developing on rig, the live server: 8 threads, its own Docker, release images still built on zxstation
applies_when: a session runs in rig's checkout (/develop/zxsanny/sunnycloud there), or before any build, test or Docker command on rig
source: 2026-12-24, the owner moves development from zxstation to rig
---

- **Power.** rig hangs on a 700 VA UPS that a release build has overloaded once (`rig-ups-overload-during-build.md`); on
  2026-12-24 `upsc eaton ups.status` also said `RB` (replace battery). `/develop/zxsanny/.cargo/config.toml` holds cargo to
  8 jobs. It does not hold the tests: give nextest `-j 8`. Look at `upsc eaton ups.load` first, run one heavy leg at a time
  and none beside a job on the graphics card. No release build on rig.
- **Docker.** Plain `docker` on rig is the engine of the live site. Test containers belong on the per-user engine, set up
  2026-12-24 (`systemctl --user status docker`, data in `/azaion/caches/docker-rootless`):
  `DOCKER_HOST=unix:///run/user/1000/docker.sock`. The test database `sunnycloud-pg18` runs there on 127.0.0.1:57432 (password
  `dev`, 500 connections); after a restart of rig start it with `docker start sunnycloud-pg18` on that engine. Never run
  `dockerd-rootless-setuptool.sh` with the normal `DOCKER_CONFIG`: it makes the per-user engine the default of plain `docker`,
  and `rig-deploy.sh` would then talk to the wrong one.
- **PostgreSQL client.** `psql`, `pg_dump` and `pg_restore` 18 are on the PATH, no wrappers needed.
- **Browser tests.** Chromium for Playwright lies in `/azaion/caches/ms-playwright` (the system disk is nearly full): run
  `PLAYWRIGHT_BROWSERS_PATH=/azaion/caches/ms-playwright bun run test:ui`. Without the variable every browser test fails with
  "download new browsers".
- **While you work** run `scripts/dev/rig-run.sh scripts/dev/test-changed.sh` (with `DATABASE_URL`): only the tests of the changed
  components and of those that depend on them. CI runs all.
- **Full suite.** The owner allows full test runs with up to 24 threads (2026-12-25, standing, also with the weak UPS battery). **Always through `scripts/dev/rig-run.sh`** (it guards the UPS; without it a run cut the server's power that evening). The run of that day: `NEXTEST_TEST_THREADS=24`, pinned to 20 CPUs, in a
  `systemd-run --user --scope` whose `CPUQuota` a small loop raised from 800 % while `ups.load` stayed under 66. 16 minutes with
  the instrumented build, load 71 % at most. The database tests refuse a server that holds other databases: drop your own first.
- **Acceptance stack: only without its sandbox (N29, the owner's word of 2026-12-25).** AppArmor refuses the units' sandbox
  (`TemporaryFileSystem=`, `PrivatePIDs=`): every unit restarts with `226/NAMESPACE` and the logs stay empty. Until
  `acceptance-up.sh` has a setting for it (`hygiene.md`, entry 5), run a scratch copy of the script that, right after it sources
  `acceptance-lib.sh` (by its full path), sets `service_isolation() { isolation=(--property=NoNewPrivileges=yes); }` and
  `PROCESSES=(api worker)`, and that does not wait for "worker ops" (never ready without decoders). Keep `ACC_HOST` unset, so
  everything listens on 127.0.0.1. Also set `DOCKER_HOST` as above (else its database lands on the live site's engine),
  `DECODER_INIT=/usr/libexec/docker/docker-init` and `ACC_SKIP_BUILD=1` with binaries built before. No previews that way: the
  decoders refuse to run unisolated.
- **Disk.** The system disk is nearly full (13 GB free). Everything large goes to `/azaion`: `~/.cargo` and `~/.rustup` are
  links to `/azaion/caches`, `/develop` is a link to `/azaion/dev`.
- **Not on rig:** Flutter and the Android SDK, the ssh aliases of the Mac and the Windows laptop, `secrets-dev/` (on zxstation).
- `rig-deploy.sh` calls `ssh rig`: deploys run from zxstation, where the images are built.
- One `/autodev` main session on `dev` at a time: zxstation or rig (`sessions-on-two-hosts-do-not-see-each-other.md`).
- The disk `/azaion` is shared by all projects. When another one builds images, tests fail with "database unavailable" or
  "connect as the API role: Unavailable" after 5 s (13 of 4,982 in loop 41, and 9 more on timing; `/proc/pressure/io` showed 80 %). Do not chase
  them one by one: repeat them against a database in memory: `docker run -d --name sunnycloud-pg18-gate -e POSTGRES_PASSWORD=dev
  --shm-size 1g --tmpfs /var/lib/postgresql:rw,size=24g -p 127.0.0.1:57441:5432 postgres:18-trixie -c max_connections=500
  -c fsync=off -c full_page_writes=off -c max_slot_wal_keep_size=1GB`, `DATABASE_URL` on port 57441, remove it afterwards.
- **A slow test in an unoptimised build** may be generic code: it is compiled in the crate that uses it, so `opt-level` on the library
  (ciphers, sqlx) changes nothing. Set it for our crate (`src/Cargo.toml`, `[profile.dev.package]`) and measure.
- **The SSD of `/azaion` falls to about 47 MB/s** after some 40 GB written in one go; tests then fail on the database after 5 s. Wait, or use the
  database in memory above. `rig-run.sh` also refuses or slows a run while another job heats the processors: repeat later, never go around it.
- **Failures only on time limits in a full run** (loop 53): `check-coverage.sh` starts 18 tests at once, whatever the guard
  allows. Beside jobs of other projects the guard gave 1 to 8 cores: 1 and 22 failures, then a kill at 414 W. With
  `NEXTEST_TEST_THREADS=8` after ten calm minutes (`ups.load` under 55, processors under 85 C, graphics card idle) all 5,003 passed
  in 254 s. Wait for the calm first; a run beside other jobs costs an hour and proves nothing.
- **`sunnycloud-daemon` takes no arguments**: `--help` starts the real daemon in the home folder (`~/.local/state/sunnycloud`).
