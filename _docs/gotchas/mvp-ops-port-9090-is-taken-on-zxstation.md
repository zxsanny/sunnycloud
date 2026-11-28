---
title: Port 127.0.0.1:9090 on zxstation belongs to another project; the MVP api's ops listener uses 9091
applies_when: the MVP api does not start, or `mvp-status.sh` shows "api ops /readyz 200" while the api unit is not running
source: 2026-11-28, MVP restart after the Docker repair
---

The archangel e2e stack (`/develop/archangel/e2e/compose`, container `archangel-gateway-1`) publishes
`127.0.0.1:9090`. The MVP api used the same address for its ops listener, so it could not bind, and the status script's
hardcoded `http://127.0.0.1:9090/readyz` got archangel's 200 and looked healthy.

Now the api's ops listener is `SUNNYCLOUD_OPS_ADDR=127.0.0.1:9091` (`deploy/mvp/mvp.env.example`, and the local copy in
`secrets-dev/mvp.env`), and `mvp-up.sh` / `mvp-status.sh` probe the addresses from `mvp.env`. The other project's
container is not ours to stop. Check what holds a port with `ss -ltnp` and `docker ps --format '{{.Names}} {{.Ports}}'`.

Also (found 2026-11-28, cumulative review 140-142): the `sunnycloud healthcheck` command still probes `127.0.0.1:9090` (`src/server/src/healthcheck.rs:15`), so on zxstation `scripts/dev/mvp-cli.sh healthcheck` answers healthy from the other project's listener even while the api is down. Use the MVP scripts' status (`scripts/dev/mvp-status.sh`, which read the ops ports from `mvp.env`) until backlog `mvp-ops-port-leftovers` lands.
