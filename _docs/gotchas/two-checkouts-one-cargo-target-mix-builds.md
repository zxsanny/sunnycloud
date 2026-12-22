---
title: Two checkouts that share one Cargo target folder can run each other's old code
applies_when: running tests on an exported or second copy of the tree with CARGO_TARGET_DIR pointing at the main checkout's src/target
source: loop 14 (lent computers), 2026-12-22
---

Cargo decides by file time. After a build of the copy, the main checkout's older files look "fresh", and its tests may link
the copy's library (and the other way round): code that was just written seems to be missing, or an old failure stays.

Before building in the other tree, touch what differs between the two, and never build in both at once:

```bash
git ls-files -m -o --exclude-standard src | grep -E '\.(rs|toml|sql|txt)$' | xargs touch
```
