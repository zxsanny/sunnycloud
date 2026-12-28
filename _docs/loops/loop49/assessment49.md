# Feature assessment — loop 49

loop: 49
feature: rust-shared-build-cache
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | First build in a second worktree with and without the cache: wall, processor time, disk | covered | the result table of the item |
| 2 | Rebuild after a change in one component and in `src/contracts` | covered | the same; three rounds each, no slowdown beyond the spread of processor time |
| 3 | Size limit, on `/azaion` | covered in the trial | 20 GB set, at most 0.8 GB used |
| 4 | A build without `sccache` | nothing to test | no build setting changed |
| 5 | Adopted or refused with numbers | covered | refused |
