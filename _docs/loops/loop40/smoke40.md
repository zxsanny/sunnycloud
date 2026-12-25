# Loop 40 smoke

LOCAL_URL: http://localhost:18800 (acceptance stack)
Commit: 0d85cc58

`walk.spec.ts` beside this file does all six checks. Start the acceptance stack, copy the file to `tests/e2e/tests/`,
run `bun run test walk` in `tests/e2e`, remove the copy.

- [ ] 1 A folder of 1,000 files: `alpha` and `zulu` are both on top before scrolling, with one folder request
- [ ] 2 Scrolling to the last file adds no folder
- [ ] 3 Another device adds, renames and deletes a folder: the grid follows at once
- [ ] 4 The list keeps its order by name and asks for no folders
- [ ] 5 `kind=file` is refused with 400
- [ ] 6 A person the folder is shared with sees both folders on top

## Agent walk

NOT RUN on rig, 2026-12-25: the stack does not start there (need N29). The walk script itself has therefore never run
to its end either.

## Gates before the commit (rig, 2026-12-25, at most 24 threads)

CI-parity: PASS.
- `rust-lint.sh`: all 9 steps
- Whole workspace with coverage: 4,967 tests, 4,965 passed, 2 failed; both passed 15 of 15 repeats, neither is in code
  of this loop: `serve_stop::sigterm_runs_the_shutdown_in_order_...` (a held long-poll without an answer; seen before
  under load in batch 142) and `put_caps::put_block_an_exhausted_buffer_...` (one connection still closing)
- Coverage 86.83 %, every critical path above its floor
- Feature legs (`vault`, `test-clock`): passed; the five quick `check-*` scripts: passed
- Web: 1,650 unit tests, 28 browser tests, types, lint, build, notices, audit, Word engine, API drift: passed
- UPS load of rig: 71 % at most
