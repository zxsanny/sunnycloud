---
kind: queue-item
order: 500
source: batch 166 review (AZ-4513)
origin: agent
severity: low
depends_on: [AZ-4521]
status: blocked
blocked_on: N7 (2026-12-19: the installer always sets a space limit, so "skip the walk without a limit" helps no real install; the item decides after the first copy of a real volume is measured)
created: 2026-12-06
scanned: 2026-12-07
---
# Data server volume usage at scale

**Origin**: batch 166 review (AZ-4513), 2026-12-06. Not ticketed.

`StoredBlobs::volume_usage` walks the whole blob folder to sum the held bytes, and the copy engine reads it once per
copy step. During a first full copy of a large volume (hundreds of thousands of files) that is one full walk per step,
so the total work grows with the square of the file count. Free bytes alone are cheap (`statvfs`); only the space
limit needs the held bytes, and the default has no space limit.

Candidate fixes, simplest first: skip the walk when no space limit is set; or keep the held figure in the engine
(walk once at start, add each installed file, walk again when the figure says "full"). Decide when AZ-4521 types the
space limit setting, or when the first copy of the real volume (N7) is measured.
