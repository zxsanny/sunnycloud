# Feature assessment — loop 52

loop: 52
feature: revision-delete-missing-index
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | Deletes at 20,000 and 200,000 files, before and after | covered | the item's table: about the same after |
| 2 | Cost of the write side and size of the index | covered | no measurable difference; 6.2 MB for 200,000 files |
| 3 | `upload_sessions` measured, index only if needed | covered | 1.1 s against 14 ms with 20,000 sessions: index added |
| 4 | How long the migration blocks writes | covered | 0.1 s for 200,000 files; why not `CONCURRENTLY` is written down |
