---
kind: queue-item
order: 500
source: found in batch 162 (AZ-4512 review)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-06
scanned:
---

# Staged blob files left by a crash are never removed

An offer stages its candidate as `<id>.stage-<16 hex>` beside the blob file (`src/components/04_blobstore/src/stored/stage.rs`).
A failed or cancelled offer removes it (`StageCleanup`), but a process killed mid-transfer leaves it. It is never read as
the blob; the orphan sweeper only counts it as a foreign name, so its space stays used. On a data server copying large
files across restarts this can add up. Fix: the orphan sweeper (or the start of the data-server role) removes staging
names older than a bound, re-checking that no offer for that blob is running.
