---
title: The light browser specs of two checkouts cannot run at the same time
applies_when: `bun run test:ui` stops at once with "http://localhost:4173 is already used", or fails with ENOENT on `/tmp/sunnycloud-web-ui-results/...`
source: 2026-12-17, loop 1, batch 241
---

- `playwright.ui.config.ts` serves the built app on the fixed port 4173. A second checkout of this repository (a worktree session) that
  runs its specs at that moment holds the port.
- Look whose it is: `ss -ltnp | grep 4173`, then `readlink /proc/<pid>/cwd`. Do not stop it. A run takes about half a minute; wait and
  repeat.
- The specs also count parallel requests ("up to four lanes"), so they fail on a machine that is busy with something heavy.
- The folder for recordings is shared too, and a run empties it at its start: the run of the other checkout then fails with ENOENT
  (2026-12-17, vault worktree). Give yours its own: `UI_OUTPUT=<folder> bun run test:ui`. The build with the vault page uses port 4174.
