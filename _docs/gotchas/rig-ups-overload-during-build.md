---
title: A release build on rig can overload its UPS and cut the power of the whole server
applies_when: before `rig-deploy.sh deploy`, or any long CPU or GPU job on rig
source: 2026-12-23, the release of ef7cea45
---

- rig hangs on an Eaton UPS of 700 VA. On 2026-12-23 at 14:54 the server lost its power four minutes into the build of a release;
  the UPS had said "overloaded" on and off since the build began. The owner confirmed the cause: the UPS is too weak.
- Look first: `ssh rig 'upsc eaton ups.load ups.status'`. It read 20 % at rest and 86-98 % with one job on the graphics card alone.
- A build held to 8 of 32 threads still took it to 100 % beside that job.
- `docker kill` does not stop a build in a buildx container: the container starts again. End the `docker compose build` process
  first, then `docker buildx rm --force <builder>`.
- An image finished in the last seconds before a power cut may be damaged: build it again.
- **It happened again on 2026-12-25 at 20:09**, by a test run of an agent: 16 test threads and a compile at `CPUQuota=1400%`
  with no guard on the UPS load. The live site was down for about three minutes; the database recovered by itself.
  Every heavy command on rig now goes through `scripts/dev/rig-run.sh COMMAND`: it measures first, starts with 2
  cores, gives more only while the whole server takes under 290 W, takes them back from 330 W and kills the command at 375 W.
  The owner's limit is 400 W (2026-12-25: the UPS gives 410 W at most; `ups.load` is a percentage of that). Temporary: the
  server moves to a better power supply around mid-January 2027. Never a bare `systemd-run` with a fixed limit.
- `/tmp` (the scratchpad too) is in memory: a power cut empties it. Per-user containers stay stopped after a restart.
