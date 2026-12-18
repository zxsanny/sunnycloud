---
title: A new git worktree's files are not readable by "others", so the acceptance database cannot read its init script
applies_when: starting the acceptance stack (or any container with a bind mount from the checkout) in a linked worktree under /develop/zxsanny
source: loop 3 (drive-like-files), 2026-12-18, AZ-4701
---

`/develop/zxsanny` gives new files the group `bellator` and mode 770 (setgid folder plus a default ACL), so a worktree made
with `git worktree add` has `deploy/postgres/initdb.d` as `drwxrws---`. The Postgres container runs as another user, cannot
list `/docker-entrypoint-initdb.d/`, exits with code 2, and `acceptance-up.sh` ends with "the database did not become ready
in 90 s". The main checkout is older and has 775.

Fix in the worktree, before the first start: `chmod -R o+rX deploy` (git tracks only the execute bit, so nothing shows as
changed), then `scripts/dev/acceptance-down.sh && scripts/dev/acceptance-up.sh`.
