---
title: Developing on rig, the live server: 8 threads, its own Docker, release images still built on zxstation
applies_when: a session runs in rig's checkout (/develop/zxsanny/sunnycloud there), or before any build, test or Docker command on rig
source: 2026-12-24, the owner moves development from zxstation to rig
---

- **Power.** rig hangs on a 700 VA UPS that a release build has overloaded once (`rig-ups-overload-during-build.md`); on
  2026-12-24 `upsc eaton ups.status` also said `RB` (replace battery). `/develop/zxsanny/.cargo/config.toml` holds cargo to
  8 jobs. It does not hold the tests: give nextest `-j 8`. Look at `upsc eaton ups.load` first, run one heavy leg at a time
  and none beside a job on the graphics card. No release build on rig.
- **Docker.** Plain `docker` on rig is the engine of the live site. Test containers belong on the per-user engine:
  `DOCKER_HOST=unix:///run/user/1000/docker.sock` (data in `/azaion/caches/docker-rootless`, set in
  `~/.config/docker/daemon.json`). It needs `uidmap` and `slirp4netns` from apt. `dockerd-rootless-setuptool.sh install`
  needs `--force` beside the live engine and makes `rootless` the default context: set it back with `docker context use default`,
  or `rig-deploy.sh` and the owner's own commands talk to the wrong engine.
- **Disk.** The system disk is nearly full (13 GB free). Everything large goes to `/azaion`: `~/.cargo` and `~/.rustup` are
  links to `/azaion/caches`, `/develop` is a link to `/azaion/dev`.
- **Not on rig:** Flutter and the Android SDK, the ssh aliases of the Mac and the Windows laptop, `secrets-dev/` (on zxstation).
- `rig-deploy.sh` calls `ssh rig`: deploys run from zxstation, where the images are built.
- One `/autodev` main session on `dev` at a time: zxstation or rig (`sessions-on-two-hosts-do-not-see-each-other.md`).
