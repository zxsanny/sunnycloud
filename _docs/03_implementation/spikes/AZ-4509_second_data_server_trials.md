# AZ-4509: trials for the second data server

Throwaway data only. The live database and files were not replicated or copied. No addresses, keys or secrets here.

## Host facts (read only, 2026-12-04, repository at `80ce70f`)

| host | fact |
|------|------|
| rig | PostgreSQL 18.6 in the `db` service on the Compose network `backend`, port not published; `wal_level=replica`, `max_wal_senders=10`, `max_replication_slots=10`, `max_slot_wal_keep_size=-1` (no bound), `ssl=off`; no `pg_hba.conf` entry for replication from outside the container; database about 10 MB |
| rig | the deploy account has no passwordless sudo; sunnycloud's secret files belong to that account |
| zxstation | Ubuntu 26.04; one rootful Docker engine shared by several projects; every login account is an administrator (`sudo`, with a password) and a member of the `docker` group; `rootlesskit` and `podman` are not installed (installing needs root) |
| zxstation | `/develop` 186 GB free, `/` 98 GB free; the 1.8 TB disk of need N7 is not mounted and its contents are unread |

## T1: S1-6, who can read a key file on zxstation (AC-4)

A sample file (not a key) in a scratch folder, given to an unused uid that stands for the data server's own account, folder
0700, file 0400. Run from the working account, without sudo.

| attempt | result |
|---------|--------|
| plain read | refused (`Permission denied`) |
| read through a short-lived container on the shared engine (no network, folder mounted read only) | **succeeded** |

The sample was removed afterwards.

What follows:

- A data server under its own system account refuses ordinary reads by other accounts, whether it runs as native services or
  under a rootless engine of that account: both leave files of that account on disk, which is what the trial represents.
- Neither refuses an account that can use the shared rootful engine: it reads any file of the host.
- Only taking an account out of the `docker` group (and any other group that gives the same power) closes this path for it.

Not tried: an attempt from a separate account without administrator rights (creating one needs root); a rootless engine of
its own (not installed; it cannot change the second result).

## T2: link throughput between rig and zxstation, ssh (baseline, nothing written on rig)

| direction (opened from zxstation) | amount | time | rate |
|-----------------------------------|--------|------|------|
| rig to zxstation | 200 MiB, twice | 6.46 s, 6.38 s | about 32 MB/s |
| zxstation to rig | 50 MiB | 2.09 s | about 25 MB/s |

Connection set-up alone: 0.42 s. Both include it.

## T3: database replication inside a WebSocket, on one host (AC-2, local half; 2026-12-05)

The link chosen in D8 carries PostgreSQL replication inside an authenticated WebSocket to the main server's web address.
No such code exists yet, so a throwaway prototype was built from the crates the API already uses (axum 0.8.9 with `ws`,
tokio-tungstenite 0.29.0): a server that upgrades `/tunnel` after a bearer check and forwards bytes to one fixed database
address, and a client that listens on a local port and opens one WebSocket per connection. Two throwaway PostgreSQL 18
containers on zxstation (no live data), the standby taking its base copy and streaming through the tunnel. Everything was
removed afterwards. Nothing on rig was touched.

| measure | result |
|---------|--------|
| upgrade without the token | refused, 401 |
| raw tunnel throughput (200 MiB, one way) | about 1.3 to 1.6 GiB/s through the tunnel, 2 to 3 GiB/s direct: the tunnel is not a limit on any real link |
| base copy of a 203 MB database | 8.8 s through the tunnel, 7.6 s direct, with a fast checkpoint; 99 s and 187 s with the default spread checkpoint (the copy waits on the main server's checkpoint pace, not on the link) |
| delay when idle (one small write per second, replay lag seen by the main side) | 5 to 15 ms, one sample 60 ms |
| delay under a write burst (pgbench, 8 clients, 30 s, about 350 tps) | at most 61 ms and 8 KB behind; both sides ended with the same rows |
| main database container restarted | streaming again after 8 s, no action |
| main database container removed and recreated on the same volume | streaming again after 9 s, no action |
| tunnel's main-side end stopped for 3 s (stands for an API restart) | the standby logged the lost connection and streamed again 5 s after the stop, from where it was |

What follows for the tasks: the data server's first copy asks for a fast checkpoint; the API's end of the tunnel needs no
state, because the standby resumes from its own position; root was needed for nothing (the trial used the shared engine,
which D10 takes away from the working account, so the real install runs under the data server's own account).

Not tried here, and why: the path between the two hosts through the public proxy. It needs a throwaway endpoint on rig
(a change on a shared host) and the real one arrives with the replication task (AZ-4518), whose acceptance carries it:
delay and file speed rig to zxstation through the proxy, and what the proxy does to a long-lived connection.

## T4: the public path (read only, 2026-12-05)

| check | result |
|-------|--------|
| WebSocket upgrade to the live realtime route without sign-in | HTTP 401 from the API: the proxy passes WebSocket upgrades through to it |
| service in front of the public name | a CDN proxy that ends TLS (its server header), then rig's own proxy: whatever crosses this path is readable to that service, which is why keys travel sealed to the data server (D11) |
