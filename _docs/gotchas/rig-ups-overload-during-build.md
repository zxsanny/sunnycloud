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
