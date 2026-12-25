# Loop 40 smoke

LOCAL_URL: http://localhost:18800 (acceptance stack)
Commit: 0d85cc58

`walk.spec.ts` beside this file does all six checks. Start the acceptance stack, copy the file to `tests/e2e/tests/`,
run `bun run test walk` in `tests/e2e`, remove the copy.

- [x] 1 A folder of 1,000 files: `alpha` and `zulu` are both on top before scrolling, with one folder request per listing
- [x] 2 Scrolling to the last file adds no folder
- [x] 3 Another device adds, renames and deletes a folder: the grid follows at once
- [x] 4 The list keeps its order by name and asks for no folders
- [x] 5 `kind=file` is refused with 400
- [x] 6 A person the folder is shared with sees both folders on top

## Agent walk

6/6 PASS on rig, 2026-12-25, `walk.spec.ts` in 29 s, no page error. Nothing for the operator.

- How it ran: the api and the worker without the systemd sandbox, on 127.0.0.1 only (the owner's word on N29); a fresh
  throwaway database; binaries and web build of 0d85cc58 (debug, not release). No decoders and no Office process, so
  previews were not part of the walk. The stack was removed afterwards.
- Two earlier runs failed on the walk script, not on the product. It expected one folder request in all, but the page reads
  its first page again when the live channel says Hello (as before this loop), and the folders with it. And it counted the
  folder tiles at the bottom of the page, where the grid has dropped the rows out of sight.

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
