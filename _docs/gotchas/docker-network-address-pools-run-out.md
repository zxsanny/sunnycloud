---
title: Docker on zxstation can run out of network address ranges; the test stack then cannot start
applies_when: `tests/run.sh` fails at "starting the system under test" with "all predefined address pools have been fully subnetted"
source: 2026-11-28, batch 141 core run
---

The daemon has no `default-address-pools` set, so it hands out about 30 bridge networks (the 172.17-31 /16 ranges and
192.168.0.0/16 in /20 slices). The machine runs several projects, and test harnesses leave networks behind; at 32
networks the test stack could not create its four (`proxy`, `backend`, `default`, `ctl-net`).

Fix used (operator, 2026-11-28): `docker network prune -f` removes only networks with no container attached (ten that
day, other projects' included; each compose recreates its network on its next `up`). Lasting fix (operator, sudo):
`default-address-pools` in `/etc/docker/daemon.json` with smaller subnets (for example `{"base":"172.80.0.0/12",
"size":24}`), then a Docker restart, which stops every running container. Check with `docker network ls | wc -l`.
