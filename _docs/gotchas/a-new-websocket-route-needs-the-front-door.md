---
title: A new WebSocket route works in tests and answers 502 behind Caddy until all front doors know it
applies_when: when adding an API route that upgrades to a WebSocket, or one answers 400 or 502 only through the web address
source: 2026-12-22, loop 18 (AZ-4748), found by the real run
---

Caddy speaks h2c to the API, which cannot carry an HTTP/1.1 upgrade, so WebSocket routes are named one by one in a matcher.
Tests against the API's own port never see this. The data server's replication tunnel (AZ-4518) had the same hole for weeks.

Add the exact path in four places: `deploy/compose/Caddyfile`, `deploy/compose/Caddyfile.mvp`, `deploy/rig/Caddyfile.rig` and
`tests/e2e/server/web-server.ts`. nginx on the live host passes every upgrade. Check it with `curl --http1.1` and the upgrade
headers through a real Caddy: 101, not 502.
