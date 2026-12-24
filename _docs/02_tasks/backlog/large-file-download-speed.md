---
kind: queue-item
order: 500
source: AZ-4785 measurement, _docs/03_implementation/batch_AZ-4785_loop33_report.md
origin: agent
severity: high
depends_on: []
status: blocked
blocked_on: N25 (2026-12-24: its measurement runs on GitHub machines, which do not start until the owner verifies the email address)
created: 2026-12-23
scanned:
---
# One large file downloads at about a third of the link speed

AC-2 asks for at least 90 % of 1 Gbps (about 112 MB/s) for one large file at a round trip of at most 20 ms. Measured on
2026-12-23: 1 GiB takes 25 to 27 s, about 40 MB/s. The client asks for one 2 MiB block, waits for all of it, checks it, and
only then asks for the next: 512 times 43 ms. That was so before loop 33 too.

## Outcome
One large file downloads at 90 % of the link, with memory bounded by the number of blocks under way.

## Code sections
- `src/sync-core/src/download.rs`: `fetch_blocks`. Phones use it too (`src/mobile_backup`, `src/mobile_vault`), so memory matters.
- `src/desktop/daemon/src/change_applier/downloads.rs`: up to 32 files at once; the blocks of all files together need one bound.

## Checks
- Each block is still verified before it is written, and a resume continues at the first missing block.
- Measured by hand with the setup of AZ-4785; no performance test joins the suites (owner, 2026-12-02).
