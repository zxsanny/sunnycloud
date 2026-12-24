---
kind: queue-item
order: 520
source: loop 37, src/web/src/pages/files/gridLayout.ts
origin: operator
severity: low
depends_on: []
status: claimed
loop: 40
blocked_on:
created: 2026-12-24
scanned:
---
# In a folder with more than 200 entries, the grid shows some folders only after scrolling

The grid shows folders above the files, but the server lists both together by name, 200 at a time
(`src/components/02_tree/src/reader_repo.rs`, `ORDER BY n.name_key`). A folder on a later page joins the folder tiles at the
top only when that page is loaded, so a person who scrolls the files does not see it arrive, and the files move down.

## Outcome
Every folder of the open folder is among the folder tiles from the start, also with thousands of files.
