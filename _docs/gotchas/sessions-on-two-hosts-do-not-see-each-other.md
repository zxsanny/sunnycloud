---
title: An autodev session in a second clone (the Mac) does not see the main session on zxstation; and the acceptance stack runs on Linux only
applies_when: starting /autodev anywhere but zxstation's /develop/zxsanny/sunnycloud, or planning a loop close from the Mac
source: 2026-12-20, loop 10 (AZ-4721), first main session in the Mac clone
---

- The session lock lives in each clone's own git dir. In the Mac clone `autodev-status.py` printed `lock free: take it`
  while zxstation's main session held its lock and was merging loop 9. Before taking the lock elsewhere, check zxstation:
  `ssh -o BatchMode=yes zxstation 'python3 ~/.claude/skills/autodev/scripts/autodev-status.py --root /develop/zxsanny/sunnycloud --lock-only'`.
- The mailbox, the `## Worktrees` registry and the runtime lock are per clone too: the Mac session cannot receive
  `REGISTER` / `DONE` from zxstation's worktrees, and never merges them. Two main sessions on `dev` (the operator allowed
  it on 2026-12-19) coordinate only through git: push the claim (specs in `todo/` with `loop:`, and the
  `_docs/loops/loop<NN>/` folder) at once, and fetch before each pick.
- `scripts/dev/acceptance-up.sh` and the MVP scripts start processes with `systemd-run --user`: the local stack, the browser
  specs against it and the loop-close smoke run on zxstation, not on the Mac. Unit tests and the CI-parity legs run on the Mac
  (`src/rust-toolchain.toml` pins 1.97.1; rustup picks it inside `src/`, whatever the Mac's default toolchain is).
