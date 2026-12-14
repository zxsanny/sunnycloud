---
title: Over `ssh zxmac`, Downloads (and other protected folders) cannot be read; an empty listing is not "no file"
applies_when: looking for or copying a file the owner saved on the Mac
source: 2026-12-14, loop 1, Sign in with Apple key
---

- macOS privacy blocks ssh sessions from `~/Downloads`: `find` says "Operation not permitted", and a zsh glob there
  only says "no matches found". Never report such a file as absent on that evidence.
- Ask the owner to copy it, in the Mac's own Terminal, to a folder ssh can read (for a secret: `~/sc-key/`, removed
  after it is taken).
