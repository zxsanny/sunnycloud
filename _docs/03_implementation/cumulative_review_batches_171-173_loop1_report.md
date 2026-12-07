# Cumulative review, batches 171-173 (loop 1)

**Date**: 2026-12-07
**Range**: `60fbf22..1a94a10` (after the review of batches 167-170 through batch 173)
**Batches**: 171 (AZ-4564 stale staged blob files, AZ-4565 decoder config and policy hygiene), 172 (AZ-4568 release compose listeners, AZ-4569 load-sensitive tests), 173 (AZ-4570 `import_hint` as `Option<bool>`)
**Verdict**: PASS (no findings)

## Cross-batch checks

- **One canonical path.** The orphan sweeper's staging-file rule (171) rebuilds each path from the parsed id and suffix, the same spelling `stored::stage` writes; no second cleanup path was added. The rig overlay (172) now inherits `volumes-init` and seccomp from the base file instead of repeating them: one definition.
- **Contracts.** `sync_core_proto.md` 3.0.0 (173) is the only contract change in the range, and its consumers (Kotlin bindings, `uniffi_surface.md`, `api_v1_surface.md` open point 29) moved with it. The server's `import_hint` stays a boolean, so no server deploy is needed.
- **Deploy.** The api's listeners on `172.29.0.2` (172) agree with the worker's default `http://api:8081` (it resolves on `backend` only) and with `sunnycloud healthcheck`, which reads `ops_addr`. The merged rig config differs only by the two listener settings.
- **Tests.** Every test change in the range proves product behaviour (171, 173) or removes host-load sensitivity without loosening a product bound (172).
- **File length.** No touched file passes 500 lines (`src/sync-core-proto/tests/dto.rs` is 480).

## Carried items

None. The discovered rows of batch 172 (the JPEG-only probe margin, the `containment` wall bound on a shared host, stray `.profraw` files) are recorded in its report as clear and accepted.
