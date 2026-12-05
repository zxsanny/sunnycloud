# Solution draft 02: one design for one, two or many servers

2026-12-04. Asked by the owner in place of an answer to D8: "2 main servers is just a my setup. Servers could be more, or
could be only 1. Research what's the best way to fulfil any configuration. I can think of bittorrent protocol to sync
between them". Evidence: three independent web research passes (files, link, database) that did not see the session's
preference. Nothing was tried hands-on except what the trials record says. Items marked nv were not verified.

## Recommendation

| part | design |
|------|--------|
| Roles | exactly one server accepts changes; zero or more others keep copies ("data servers"). A new server joins as a data server. Any of them that holds the key and a current copy can be promoted, by hand. No automatic failover at any count |
| Count | 1: today's install, nothing new (AC-22). 2: one data server. N: the same, repeated; each has its own credential, replication login, slot, bookkeeping and status |
| Files | each data server pulls stored (encrypted) files by id over HTTPS byte ranges from a source list the main server gives (today: the main server only), and verifies them against the main server's record. Later sources (other holders) are added to the list, not a new protocol |
| Database | PostgreSQL's own asynchronous streaming replication from the main server to each data server directly |
| Link | built in, over the main server's web address (the owner, 2026-12-05, card D8); enrolment automatic (D9); keys sealed to each data server (D11) |

## BitTorrent

| for | against |
|-----|---------|
| proven transfer from many holders at once; version 2 gives each file its own hash tree ([BEP 52](https://www.bittorrent.org/beps/bep_0052.html)); stored files are already encrypted | helps only when several servers hold the same file and others fill at once (rough estimate: from about 5), nothing at 1 or 2; carries files only, not the database; no "who must keep what", no delete, no proof a copy is held; the core protocol defines no peer authentication ([BEP 3](https://www.bittorrent.org/beps/bep_0003.html), [BEP 27](https://www.bittorrent.org/beps/bep_0027.html) private flag is not one) and its usual [encryption is obfuscation](https://wiki.vuze.com/w/Message_Stream_Encryption); BEP 52 is [still a draft](https://www.bittorrent.org/beps/bep_0000.html); the main Rust library [lists no v2](https://github.com/ikatson/rqbit); a changed file set changes the [torrent's identity](https://www.bittorrent.org/beps/bep_0003.html), so many small, continuously added files fit badly |

Verdict: not now. Because files are asked for by id from a source list, a swarm can be added later if many holders ever
make the main server's upload the limit.

## Other ways to move files

| candidate | why not now |
|-----------|-------------|
| [iroh-blobs](https://github.com/n0-computer/iroh-blobs) | BLAKE3 and NAT traversal fit well; its own notes say the current line is not production quality, it needs relays, and had recent [security fixes](https://www.iroh.computer/blog/iroh-blobs-push-fix). The candidate to revisit if two servers behind NAT must exchange much data directly |
| [Syncthing](https://docs.syncthing.net/specs/bep-v1.html) | a second sync engine and source of truth; conflict loser chosen by file time |
| [Garage](https://garagehq.deuxfleurs.fr/documentation/reference-manual/configuration/), [SeaweedFS](https://github.com/seaweedfs/seaweedfs/wiki/Replication) | replace the plain-file store (ADR-003); Garage wants three or more nodes that all reach each other, one copy count for everything |
| rsync over ssh | a fine backup, but knows nothing of our records, deletion rules or repair |

## Database and who is in charge

| point | finding |
|-------|---------|
| Several standbys | all asynchronous, each dials the main server; [synchronous to one standby can hang writes](https://www.postgresql.org/docs/18/warm-standby.html) |
| History kept for an absent server | unlimited by default ([`max_slot_wal_keep_size`](https://www.postgresql.org/docs/18/runtime-config-replication.html)): set a cap before the first slot; a server past it rebuilds |
| Automatic failover | [Patroni](https://patroni.readthedocs.io/en/latest/ha_multi_dc.html) needs a third place to decide; [pg_auto_failover](https://pg-auto-failover.readthedocs.io/en/main/architecture.html) needs a monitor; repmgr with two nodes needs a witness. None handles keys, files or the public name |
| Several servers accepting changes | unsafe here: sync depends on one commit order and unique names (ADR-004, ADR-005); [logical conflicts](https://www.postgresql.org/docs/18/logical-replication-conflicts.html) overwrite |
| After a promotion | other data servers get new slots on the new main server; the old one returns as a data server from a fresh base copy, its own data set aside |

## The link

Two ways hold for any count. In both the data server opens every connection. Chosen: built in (D8). Trial T3 tried it on
one host; the path between the hosts is tried in AZ-4518.

| | built in: everything over the main server's own web address | operator's own network: the product takes addresses |
|---|---|---|
| Works with | any install whose main server has a reachable web address, behind an HTTP-only proxy too; data servers behind NAT | whatever the operator builds (LAN, ssh forwarding, [WireGuard](https://www.wireguard.com/quickstart/), [Tailscale](https://tailscale.com/pricing)) |
| Database | PostgreSQL's replication carried inside one authenticated WebSocket to the API, which forwards only to its own database; our own code, security review needed | the operator's tunnel reaches the database |
| Per added server | a join code, one command | keys, accounts, firewall, often root |
| Revoking in the product | closes the way in | does not close the network path |
| Exposed to the internet | new authenticated routes, one of them leading to replication (a second secret, the replication password, is still needed) | nothing new from the product |
| Limits | a main server nobody can reach needs the operator's own network anyway; a proxy may cut idle connections; [Cloudflare's terms](https://www.cloudflare.com/service-specific-terms-application-services/) may limit bulk files on free plans (interpretation nv); speed through a proxy nv | each installation differs |
| Size | one more task (estimate, not decomposed) | no new product code |

On this owner's hosts (2026-12-04): zxstation reaches rig by ssh (about 32 MB/s); a direct connection to rig's web port
timed out (cause not checked), so the built-in way would go through the public proxy unless an address setting points it
at a private path.

Also compared: a published database port with TLS client certificates (exposes the database); userspace WireGuard
in the product (UDP, cannot use an HTTP-only name); [Nebula](https://nebula.defined.net/docs/guides/quick-start/) and
[Headscale](https://github.com/juanfont/headscale) (another service to run); iroh (NAT to NAT without a public address,
at the cost of relays and a second identity system).

## No link choice solves

- Taking over needs the promoted server to be reachable by browsers: its own public address, a port forward and a name
  change, or a tunnel service.
- The master key and secrets travel outside the link (card D11).
- Nothing fences a returned old main server by itself (OP-7).

## What changes in the drafts

| now | later |
|-----|-------|
| ADR-019: "zero or more data servers; step 1 is tried with one"; one replication login per data server | takeover picks one data server, repoints the others, raises a serving term (OP-7) |
| AZ-4510, AZ-4511, AZ-4515, AZ-4518, AZ-4520: every port, table, slot and status keyed by data server; AZ-4517 a per-server install | subsets ("keeps only some folders"), main records who holds what, repair from any holder, a stored digest so a holder without the key can verify |
| AZ-4512, AZ-4513, AZ-4516: stored files by byte range; the wanted list names its sources | other holders as sources; a swarm if ever needed |
| AZ-4510 drops the serving-authority table (it belongs to takeover) | |

Not verified: any run with two or more data servers; replication through a WebSocket; speed through the public proxy;
creating slots on a standby before promotion.
