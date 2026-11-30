---
title: After a reboot containerd can start before /develop is mounted; every image and build snapshot then looks gone
applies_when: an image build fails with "parent snapshot ... does not exist: not found", `docker images` lacks the project's images, or the host rebooted
source: 2026-11-27, batch 139 (AZ-4392): the H2 run after a reboot at 14:00:40 UTC
---

containerd's root is `/develop/containerd` (Docker's data-root is `/develop/docker`, containerd image store). After the
reboot of 2026-11-27 14:00:40 UTC, containerd started at 14:00:47 in the same second as `develop.mount`, whose log
says "Directory /develop to mount over is not empty, mounting anyway": containerd opened its root on the directory
under the mount point, so it ran on a near-empty store. Signs: `docker images` without the project's images, the
dockerd journal's "RWLayer of container ... is unexpectedly nil" at its start, and every build failing with
"failed to prepare ... parent snapshot ... does not exist: not found" (BuildKit's cache records in `/develop/docker`
point at snapshots the shadowed store does not have). A retry does not help, and neither does `docker builder prune`:
the data is intact on `/develop`, containerd just does not see it.

Fix (operator, sudo): `sudo systemctl restart containerd docker` once `/develop` is mounted (it stops every running
container on the host, other projects' included). Lasting fix: a drop-in for containerd.service with
`RequiresMountsFor=/develop` (and the same for docker.service). Check with `findmnt /develop`, then
`journalctl -b -u containerd | head` (its start must come after `Mounted develop.mount`) and `docker images`.

After the restart (2026-11-27 14:39 UTC) containerd read the real store, but `docker images` and `docker system df`
failed with "blob sha256:... expected at /develop/containerd/io.containerd.content.v1.content/blobs/... blob not
found", a different blob each call: image records on `/develop` had lost content. Likely cause (not confirmed: the
store is root-only): the shadowed containerd held its index files open from before the mount but reached content and
snapshot files by path, so its garbage collection removed real files its empty index did not know. So the restart
must come soon after such a boot, and images may have to be rebuilt or pulled again afterwards; this project's images
are all built from the repo (`tests/run.sh` builds them).

What restored a working Docker on 2026-11-27 (operator, sudo, each step reversible):
1. `systemctl stop docker.socket docker containerd`, `mv /develop/containerd /develop/containerd.broken-2026-11-27`,
   start both, `docker builder prune -a -f` (the build cache only pointed into the moved store).
2. Docker then still listed every old container (91, none running) but could neither inspect nor remove them, and they
   kept their volumes "in use" (the test database volume could not be removed, and it cannot be reused: its passwords
   are set at first init only). Stop docker, `mv /develop/docker/containers /develop/docker/containers.broken-2026-11-27`,
   `mkdir` a new one with the old one's mode, start docker. Volumes were kept; each project's `compose up` recreates
   its containers and every image is pulled or built again.
The two `.broken-2026-11-27` folders can be deleted once nothing is missed.
The daemon is shared: account `rgb` (meshbell) repaired it too at 14:59:42 (`/develop/containerd.acl-2026-11-27`,
ACLs cleared on the new store), which killed a build of this project. Check `journalctl | grep sudo` for other users'
docker or containerd commands before and during such a repair, and agree on one person doing it.

The earlier one-off "failed to prepare extraction snapshot" of batch 133 (FRICTION.md, 2026-11-27) may have had another
cause: it passed on retry, this does not.

Working beside another project on the shared daemon without touching its state (operator, 2026-11-27): this project
cleans only its own things. Its disk output: `src/target` (392 GB of Rust build output), `src/mobile/build`,
`src/server/*.profraw`. Its build-cache entries: remove them by ID (`docker buildx prune -f --filter id=<id>`, repeated
until the dependants are gone), picked by their description and the start time of its own builds. Stale cache entries
that point at base-image layers become usable again when the pinned base images are pulled (snapshots are named by
layer chain ID), so a pull of the images in the Dockerfiles' `FROM` lines and the compose `image:` lines replaces a
host-wide `docker builder prune -a`.


**Again on 2026-11-30 13:37 UTC, without a reboot** (host up 2 days, `/develop` mounted): two image builds in a row
failed with "failed to prepare extraction snapshot ... parent snapshot ... does not exist", and `docker system df`
failed with "snapshot ... does not exist: not found" (a different snapshot each call). Load was about 40 from another
project's builds at the time, so another user's prune or a containerd garbage collection on the shared store is the
likely cause (not confirmed: the store and the journal are root-only). The same repair applies (operator, sudo,
agreed with the other projects on the host); a retry does not help. Check before a long run: `docker system df` must
answer without an error.
