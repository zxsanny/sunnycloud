---
loop: 45
branch: dev
---
# Post-quantum key exchange: the Rust clients use aws-lc-rs

**Task**: AZ-4928_post_quantum_key_exchange
**Complexity**: 3 points
**Dependencies**: None
**Component**: 13 sync_core, 14 desktop daemon, 17 android_app, 01, 03, 06, 11, 21, worker
**Tracker**: AZ-4928
**Epic**: AZ-3624
**Ref**: `_docs/02_task_plans/post-quantum-key-exchange/queue_item.md` (decision D61, owner, 2026-12-27: A)

## Problem

Traffic of our own clients can be recorded today and read once quantum computers break X25519. Their TLS library `ring` has no
hybrid key exchange; browsers already have it.

## Acceptance Criteria

- **AC-1**: A client offers X25519MLKEM768 first and agrees on it with a server that has it, without an extra round trip.
- **AC-2**: The same client connects with X25519 to a server that has no hybrid group.
- **AC-3**: One TLS library in the workspace: `aws-lc-rs`. `ring` cannot come back unnoticed (a ban in `src/deny.toml`).
- **AC-4**: Licences, advisories, layering and third-party notices pass. The Linux and Android builds pass in CI, and the size of
  the phone library before and after is recorded.
- **AC-5**: The origin (rig) accepts X25519MLKEM768.

## Not in this task

The iPhone build runs on the owner's Mac, the Windows build on the Windows laptop: neither is reachable from rig, and CI has
no such job. Both stay as rows in the operator list.
