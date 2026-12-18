# Cumulative Code Review

**Batches**: 253-255 (AZ-4518 part D: tunnel client, lag watch, standby keeper and adapter; decision D26) | **Date**: 2026-12-18 | **Verdict**: PASS

## Findings

None open. The batch reviews fixed six findings (two High).

## Checked across the batches

- **One path for replication**: the standby connects only to the tunnel client's local port (`StandbySettings::tunnel_port` is the port `ReplicationTunnelClient::serve` listens on); the client opens only the main server's tunnel route; the route forwards only to the API's database; `pg_hba.conf` admits replication only from the API over TLS. Proved on a throwaway pair (batch 255), with a TCP forward in place of the WebSocket legs.
- **Same limits on both ends of the tunnel**: 64 KiB reads, a 5 s send limit and the main server's 1 MiB frame cap agree on both sides.
- **Lag fed by the keeper**: `LagWatch` takes its samples from `StandbyKeeper::step`; a sample older than the limit counts as behind. The run loop must therefore step more often than the alarm limit (a minute), which the composition root sets in AZ-4521.
- **What the bundle carries**: the password, the login and slot names, and the certificates arrive together and are written before `bundle_version`; the standby reads them from the same owner-only folder. Format 2 changed between batches 252 and 255 before any release; format 1 still reads.
- **Rebuilds only when needed**: a lost or absent slot rebuilds; a present slot, an unreachable main server or a password between versions (D21) never does, and the passfile follows the live password at each step.

## Left for wiring (named in the AZ-4518 report)

The data server image on the pinned postgres:18 (D26), the run loop calling the keeper, the tunnel client and `PgStandby::shutdown` (AZ-4521, AZ-4517), and the real-host checks AC-1, AC-9 and AC-10.
