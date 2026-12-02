---
title: Port 127.0.0.1:9090 on zxstation belongs to another project; the MVP api's ops listener uses 9091
applies_when: the MVP api does not start on its ops port, or an ops probe answers 200 while the api unit is not running
source: 2026-11-28, MVP restart after the Docker repair
---

The archangel e2e stack (`/develop/archangel/e2e/compose`, container `archangel-gateway-1`) publishes
`127.0.0.1:9090`. The MVP api used the same address for its ops listener, so it could not bind, and the status script's
hardcoded `http://127.0.0.1:9090/readyz` got archangel's 200 and looked healthy.

Now the api's ops listener is `SUNNYCLOUD_OPS_ADDR=127.0.0.1:9091` (`deploy/mvp/mvp.env.example`, and the local copy in
`secrets-dev/mvp.env`), and `mvp-up.sh` / `mvp-status.sh` probe the addresses from `mvp.env`. The other project's
container is not ours to stop. Check what holds a port with `ss -ltnp` and `docker ps --format '{{.Names}} {{.Ports}}'`.

Fixed 2026-12-02 (AZ-4449): `sunnycloud healthcheck` probes the configured `ops_addr` (a `0.0.0.0` host on `127.0.0.1`), so with the api down on 9091 it fails instead of answering from the other project's listener on 9090, and `scripts/dev/mvp-cli.sh healthcheck` is a valid check again. The MVP scripts also turn an empty or `0.0.0.0` host into `127.0.0.1` (`ops_readyz_url` in `scripts/dev/mvp-lib.sh`), so the worker's `:9092` form probes `http://127.0.0.1:9092/readyz`. Still true: port 9090 itself belongs to the other project.
