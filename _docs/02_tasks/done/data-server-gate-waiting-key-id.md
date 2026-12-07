**Fixed** in the cumulative review of batches 167 to 170 (2026-12-07): `KeyDelivery::newest_gate`, `GET /api/v1/admin/master-keys/newest/data-server-gate`, and the Data servers tab opens on it.

# The Data servers tab cannot learn which master key is waiting for data servers

**Found**: 2026-12-06, batch 170 review (AZ-4530).
**Component**: 11 http_api (admin routes), 16 web. No tracker task yet.

AZ-4530 AC-4 says that when a new master key is not yet confirmed by every active data server, the admin opens the tab
and sees the missing servers named. The gate route answers per master key id (`GET /admin/master-keys/{key}/data-server-gate`),
and the data server list carries only the key ids servers already confirmed, so nothing tells the page which key is
new. The page starts at the newest confirmed key and the admin types the id of the key being rotated in.

To close it, one small route is needed (or a field on the gate or list answer): the master key ids the main server's
ring holds that some enrolled data server has not confirmed (`KeyDelivery::gate` per id, or one call that lists them).
Then the tab can show the waiting key and its missing servers on open. Until then the override works as specified, behind
its warning, for a key id the admin names; a typo shows an empty gate, never an override of the wrong key (the override
is by id and names the servers it affects).
