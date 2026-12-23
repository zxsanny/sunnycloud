---
title: A long ACC_DATA path stops the decoders of a second acceptance stack ("path must be shorter than SUN_LEN")
applies_when: starting acceptance-up.sh with an ACC_DATA of its own, for example from a worktree under .claude/worktrees
source: 2026-12-23, loop 26
---

The decoders listen on a Unix socket below `ACC_DATA`, and Linux allows about 108 characters for that path. With a longer
one they restart for ever and `acceptance-up.sh` waits for the worker (`decoder_general: connecting`). Use a short folder,
for example `ACC_DATA=/develop/zxsanny/acc26/sunnycloud-acceptance`; `ACC_TARGET` may stay in the worktree. Run
`acceptance-down.sh` before the next start, and never two `acceptance-up.sh` of one `ACC_NAME` at once.
