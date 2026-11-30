---
title: Image builds fail with "parent snapshot does not exist": containerd started before /develop was mounted, or BuildKit's GC trims under disk pressure
applies_when: an image build fails with "parent snapshot ... does not exist", `docker system df` fails with "snapshot ... does not exist", `docker images` lacks the project's images, the host rebooted, or /develop is under about 345 GB free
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



**Another cause, without a reboot (2026-11-29 and 2026-11-30): BuildKit's garbage collector under disk pressure.**
Builds failed with "parent snapshot ... does not exist" on 2026-11-29 08:36-09:42 and 2026-11-30 13:38-13:40 UTC
(dockerd journal, `/moby.buildkit.v1.Control/Solve`), and `docker system df` failed with "snapshot ... does not exist";
the daemons had not restarted since 2026-11-27 and no image delete or prune was in `docker events`. `docker buildx
inspect` showed BuildKit's default policy: keep at least **341.8 GiB free** (about 20 % of the 1.8 TB disk), while
`/develop` had 178-244 GB free. So BuildKit's GC was trimming its cache all the time, during builds, and removed
snapshots that other builds running at the same time (this project and meshbell) still referenced. Disk pressure came
partly from this project: 230 GB of Rust build output in `src/target/`, about 90 GB of it per-worker target folders
(`w142-…` to `w151-…`) that autodev workers left behind.

Repair without sudo (done 2026-11-30 14:0x UTC): delete the stale `src/target/w*` folders (caches; gitignored),
`docker builder prune -a -f` (frees the build cache, 160.8 GB here, and drops the broken records; other projects'
next builds are slower). `docker system df` answered again and free space went to 401 GB.

Lasting fix (operator, sudo, once): `sudo scripts/dev/docker-host-setup.sh --restart` (try `--dry-run` first). It frees
space (stale `src/target/w*` folders, unused build cache, dangling images), writes the BuildKit limits below into
`/etc/docker/daemon.json` (other keys kept, old file backed up), and adds `RequiresMountsFor=/develop` drop-ins for
containerd and docker (the reboot cause above). The limits make BuildKit's GC trim only when the cache itself is large
or the disk is really full, not whenever free space is under 20 % of the disk:

```json
{
  "data-root": "/develop/docker",
  "builder": {
    "gc": {
      "enabled": true,
      "defaultReservedSpace": "20GB",
      "defaultMaxUsedSpace": "150GB",
      "defaultMinFreeSpace": "50GB"
    }
  }
}
```

`--restart` restarts docker at the end (stops the host's running containers: agree it with the other projects);
without it the limits apply at docker's next restart. Check with `docker buildx inspect` (the policy lines
show the new values). Until then: keep `/develop` above about 345 GB free, and delete a worker's
`src/target/w<batch>-<name>` folder when its batch is committed.
