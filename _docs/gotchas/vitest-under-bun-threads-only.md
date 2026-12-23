---
title: Under Bun 1.4.5 vitest runs only with the threads pool and few threads per process; Bun's Request forgets `credentials`
applies_when: vitest hangs with "Timeout terminating threads worker", says "Failed to start forks worker", or a web unit test sees `credentials: "include"`
source: 2026-12-23, the switch of the web tools from Node to Bun
---

- `forks` and `vmForks` do not start: vitest calls `child.channel.unref()`, which Bun does not have. A shim that adds it
  works, but four files took 18.9 s with it and 7 s with `threads`.
- `threads` with 18 workers in one process hangs ("Timeout terminating threads worker"). 4 and 8 workers per process did
  not. `src/web/scripts/test.sh` therefore starts up to four processes of 4. Do not raise `maxWorkers` in
  `src/web/vite.config.ts` or pass `--maxWorkers 18`.
- `new Request(url, { credentials: 'omit' }).credentials` is `include` in Bun, whatever was passed.
  `src/web/tests/setup.ts` makes a Request keep its value; that block does nothing on a runtime without the fault.
- After a Bun update, try again without the block and with more threads.
