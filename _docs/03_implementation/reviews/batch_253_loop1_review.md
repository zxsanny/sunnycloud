# Code Review: batch 253 (loop 1)

**Scope**: working tree for AZ-4518 part D1 (tunnel client, lag watch)
**Level**: medium
**Verdict**: PASS after fixes

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `tunnel_client.rs` | `serve` returned on any accept error, so one aborted connection closed the listener for good | Fixed: connection-level errors are logged and accepting goes on; resource shortages wait 1 s; other errors return |
| 2 | Low (Doc) | `standby/lag.rs` | The comment named the wrong keepalive mechanism for an idle main server | Fixed: the standby's reply request after half `wal_receiver_timeout`, and the limit it implies |
| 3 | Low (Maint) | `tunnel_client.rs` | A warning every few seconds for the whole of a main server outage | Fixed: the first failure to open warns, repeats log at info until a tunnel opens |
