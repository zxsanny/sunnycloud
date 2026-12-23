---
title: In the per-user Docker engine on zxstation only root can look up names, so image builds fail in `apt-get update`
applies_when: building an image or running a container with a user other than root on `DOCKER_HOST=unix:///run/user/1000/docker.sock`
source: 2026-12-23, loop 32 (tests/run.sh --profile android-emu: "Temporary failure resolving 'deb.debian.org'")
---

`/develop` has a default ACL `other::---`, which every folder made below it inherits, also the engine's data folder
(`/develop/zxsanny/.local/share/docker`). The engine then writes each container's `/etc/resolv.conf` and `/etc/hosts` as 0640, and `apt`
(user `_apt`) and every service that does not run as root cannot read them. As root the same lookup works, which hides the cause.

Check: `docker run --rm --entrypoint ls <image> -l /etc/resolv.conf` shows `-rw-r-----`.

Repair (not done yet, asked of the owner): take the default ACL off the engine's own folders; the data folder itself stays closed to
others. The engine also uses the storage driver `vfs`, which keeps a whole copy for each layer of an image.
