---
title: In the per-user Docker engine on zxstation only root can look up names, so image builds fail in `apt-get update`
applies_when: building an image or running a container with a user other than root on `DOCKER_HOST=unix:///run/user/1000/docker.sock`
source: 2026-12-23, loop 32 (tests/run.sh --profile android-emu: "Temporary failure resolving 'deb.debian.org'")
---

`/develop` has a default ACL `other::---`, which every folder made below it inherits, also the engine's data folder
(`/develop/zxsanny/.local/share/docker`). The engine then writes each container's `/etc/resolv.conf` and `/etc/hosts` as 0640, and `apt`
(user `_apt`) and every service that does not run as root cannot read them. As root the same lookup works, which hides the cause.

Check: `docker run --rm --entrypoint ls <image> -l /etc/resolv.conf` shows `-rw-r-----`.

Repair, done 2026-12-23 with the owner's yes (it comes back if the data folder is made anew): in `/develop/zxsanny/.local/share/docker`

- `find containers buildkit -xdev -type d -user $(id -u) -print0 | xargs -0 setfacl -k`
- `chmod o+r buildkit/executor/resolv*.conf`: builds reuse this file, which was written before.

Not repaired yet (N24): `vfs` (the stored images) and `volumes` have the same rule. Every folder that a program makes inside a container
then comes out `drwxrwx---`, whatever its umask. PostgreSQL's start script makes `/var/lib/postgresql/18` as root and its own user cannot
enter it: "mkdir: cannot create directory '/var/lib/postgresql/18': Permission denied", the test database stays unhealthy. Proof: on a
volume without the rule (`volume-nocopy`, or Docker copies the rule from the image) it starts. The files of stored images belong to ids
of the engine, so their repair runs inside its user namespace.

The data folder itself stays closed to others. The rights before: `~/.local/state/docker-acl-backup-2026-12-23.txt` (`setfacl --restore`).
The engine also uses the storage driver `vfs`, which keeps a whole copy for each layer of an image: watch the free space.
