---
kind: queue-item
order: 900
source: found in passing
origin: agent
severity: medium
depends_on: []
status: blocked
blocked_on: fewer than five entries
created: 2026-12-10
scanned:
---
# Hygiene: small findings that share one loop

1. **A batch whose answer was lost more than 48 hours ago makes conflict copies** (medium; batch 185). The server's
   receipt is gone (`commit_receipt_ttl`), so the replay answers `upload_session_gone` for files that were committed, and
   the host uploads them again. `contracts/03_transfer/client_protocol.md` 2.4: list the folder instead.
   `src/mobile_backup/src/backup/sink.rs`, `src/desktop/daemon/src/pair_worker/uploads.rs`. Check: after such a replay the
   folder holds one copy of each file.
