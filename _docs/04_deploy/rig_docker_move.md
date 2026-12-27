# Plan: move rig's Docker to `/azaion-media`, held under 300 GB

Status: plan of 2026-12-27, nothing done yet. Every step marked `sudo` is the owner's. Stops **every** container on rig once.

**Why.** Docker and CI write most of what `/azaion` takes, and that SSD drops to about 50 MB/s after some 28 GB
(`_docs/gotchas/rig-ssd-is-slow-after-28-gb.md`). The Rust builds are on the same disk.

**How.** Docker gets a disk of its own inside one file, `/azaion-media/docker.img`, 300 GB at most. It is mounted at the path Docker
uses today, `/azaion/ci-cd/docker`, so no container, compose file or bind mount changes. The file takes only the space that is in use.
When it is full, Docker gets "no space left"; the other files on `/azaion-media` are not touched.

## Decide first: the live data is on that disk

sunnycloud's database and files are in `/azaion-media/sunnycloud`. After the move, a heavy CI job can slow that disk, and the live site
with it. Today the site shares a disk with neither CI nor the Rust builds for its data. Two ways to live with that:

- **Move, then watch the site during CI** (steps 1 to 7). If it gets slow, go back (step 6) or put CI on a new SSD.
- **Buy an SSD for Docker first** and use this same plan with its path in place of `/azaion-media`. One move instead of two, and the
  live data stays alone. Recommended when a purchase is near.

## Numbers (2026-12-27)

| | Now | After step 1 |
|---|---|---|
| Images | 168 GB | 95-140 GB |
| Volumes | 103 GB (67 GB of it Forgejo) | 103 GB |
| Build cache not shared with images | 119 GB | 0, later at most 40 GB |
| Together | about 390 GB | about 200-240 GB |

`docker system df` shows 214 GB of build cache, but 95 GB of it is shared with images and counted twice. `/azaion-media` has 888 GB free.

Time: about 1.5 hours of copying while everything runs. The outage is the last copy and the restart; step 3 measures it (guess: 10-30
minutes). Do it at night, with no CI job, build or test running.

## 1. Clean up (everything keeps running)

No `docker image prune -a` and no `docker volume prune`: the first deletes the images sunnycloud rolls back to, the second can delete data.

```bash
docker builder prune -a -f
```
```bash
docker image prune -f
```
```bash
sudo du -sxh /azaion/ci-cd/docker
```

Go on only under **240 GB**. If it is more, look at the large images that no container uses (`docker images`) and remove them by name, after
asking their project: on 2026-12-27 two of one project held 23 GB. Volumes of ended CI jobs (`wp_…_default`) held 20 GB; they go with
their stopped container.

## 2. Make the 300 GB disk

First tell the SSD which space is free; it recovers its speed faster after that. Best some hours before step 3.

```bash
sudo fstrim -v /azaion-media
```
```bash
sudo truncate -s 300GB /azaion-media/docker.img && sudo chmod 600 /azaion-media/docker.img && sudo mkfs.ext4 -m 1 -L rig-docker /azaion-media/docker.img
```
```bash
sudo mkdir -p /mnt/docker-new && sudo mount -o loop,nosuid,nodev,noatime /azaion-media/docker.img /mnt/docker-new
```

## 3. Copy while everything runs

Run it in `tmux`. The limit of 45 MB/s keeps the disk usable for the live site. Exit code 24 (files vanished) is normal here.

```bash
sudo rsync -aHAXxS --numeric-ids --bwlimit=45m --info=progress2 /azaion/ci-cd/docker/ /mnt/docker-new/
```

Then once more, timed. This is about how long the last copy in step 4 will take; if it is longer than the outage you accept, stop here.

```bash
time sudo rsync -aHAXxS --numeric-ids --delete /azaion/ci-cd/docker/ /mnt/docker-new/
```

## 4. Switch (the outage)

1. Pause the CI servers' queues, wait until no job runs, then write down what runs. `docker stop` tells Docker not to start a container
   again by itself, so this list is needed at the end.

   ```bash
   docker ps --format '{{.Names}}' > ~/docker-running.txt && wc -l ~/docker-running.txt
   ```
2. Stop the containers, then Docker. The second line must print nothing.

   ```bash
   docker stop -t 60 $(docker ps -q) && sudo systemctl stop docker.socket docker.service
   ```
   ```bash
   findmnt -rno TARGET | grep '^/azaion/ci-cd/docker'
   ```
3. The last copy, then a comparison that must print nothing.

   ```bash
   sudo rsync -aHAXxS --numeric-ids --delete /azaion/ci-cd/docker/ /mnt/docker-new/
   ```
   ```bash
   sudo rsync -aHAXxSn --numeric-ids --delete --itemize-changes /azaion/ci-cd/docker/ /mnt/docker-new/
   ```
4. Keep the old folder under another name and mount the new disk in its place.

   ```bash
   sudo umount /mnt/docker-new && sudo mv /azaion/ci-cd/docker /azaion/ci-cd/docker.old && sudo mkdir -m 710 /azaion/ci-cd/docker
   ```
   ```bash
   echo '/azaion-media/docker.img /azaion/ci-cd/docker ext4 loop,nosuid,nodev,noatime,nofail,x-systemd.requires-mounts-for=/azaion,x-systemd.requires-mounts-for=/azaion-media 0 0' | sudo tee -a /etc/fstab
   ```
   ```bash
   sudo systemctl daemon-reload && sudo mount /azaion/ci-cd/docker && df -h /azaion/ci-cd/docker
   ```
5. Docker must never start without that disk: it would begin with an empty store.

   ```bash
   printf '[Unit]\nRequiresMountsFor=/azaion/ci-cd/docker\n' | sudo tee /etc/systemd/system/docker.service.d/requires-disk.conf
   ```
6. Limit the build cache to 40 GB. Save `/etc/docker/daemon.json` as `/etc/docker/daemon.json.before-move`, then add this key beside
   `dns` and `runtimes`, and check the file:

   ```json
   "builder": {"gc": {"enabled": true, "defaultReservedSpace": "10GB", "defaultMaxUsedSpace": "40GB", "defaultMinFreeSpace": "40GB"}}
   ```
   ```bash
   sudo dockerd --validate --config-file /etc/docker/daemon.json
   ```
7. Start everything.

   ```bash
   sudo systemctl daemon-reload && sudo systemctl start docker.socket docker.service && xargs docker start < ~/docker-running.txt
   ```

## 5. Check

- `docker ps --format '{{.Names}}' | sort | diff - <(sort ~/docker-running.txt)` prints nothing; no container is `unhealthy` or restarting.
- `https://drive.zxsanny.com/api/v1/server-info` answers 200, and you can sign in and open a file.
- Forgejo shows its repositories; one CI job runs to the end. Watch the site and `iostat -dxm sda 5` while it does.
- Resume the CI queues.
- At the next planned restart of rig: `findmnt /azaion/ci-cd/docker` shows the disk and all containers are back.

## 6. Go back

Possible until `docker.old` is deleted. What containers wrote into volumes after the switch is lost (Forgejo pushes, for example), so decide
within the first hours. sunnycloud's own database and files are not in Docker's folder and stay as they are.

```bash
docker stop -t 60 $(docker ps -q); sudo systemctl stop docker.socket docker.service && sudo umount /azaion/ci-cd/docker && sudo rmdir /azaion/ci-cd/docker && sudo mv /azaion/ci-cd/docker.old /azaion/ci-cd/docker
```

Then remove the new line from `/etc/fstab` and the file `requires-disk.conf`, put `daemon.json.before-move` back, and run point 7 of step 4.

## 7. Stay under 300 GB

- A nightly job removes untagged images older than two days (450 of them had piled up). It touches no tagged image and no volume.

  ```bash
  printf '[Unit]\nDescription=Remove old untagged Docker images\n[Service]\nType=oneshot\nExecStart=/usr/bin/docker image prune -f --filter until=48h\n' | sudo tee /etc/systemd/system/docker-prune.service && printf '[Unit]\nDescription=Remove old untagged Docker images every night\n[Timer]\nOnCalendar=*-*-* 04:30\nPersistent=true\n[Install]\nWantedBy=timers.target\n' | sudo tee /etc/systemd/system/docker-prune.timer && sudo systemctl daemon-reload && sudo systemctl enable --now docker-prune.timer
  ```
- Look at `df -h /azaion/ci-cd/docker` weekly. Over 85 %, clean up: a full disk stops every container that writes, live ones included.
- Forgejo's data (67 GB) is the largest part and only grows: check its packages and large files first.
- The weekly `fstrim` covers the new disk too, so space Docker frees goes back to `/azaion-media`.
- After a week without trouble: `sudo rm -rf /azaion/ci-cd/docker.old`, then `sudo fstrim -v /azaion`.
