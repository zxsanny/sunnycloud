---
title: A new git worktree's files are not readable by "others", so the acceptance database cannot read its init script
applies_when: starting the acceptance stack, a compose or e2e stack (any container with a bind mount from the checkout) in a linked worktree under /develop/zxsanny; also "password authentication failed for user sunnycloud_migrator" in `tests/run.sh --profile core`
source: loop 3 (drive-like-files), 2026-12-18, AZ-4701; loop 4, AZ-4704 (other stacks, the ACL fix)
---

`/develop/zxsanny` gives new files the group `bellator` and mode 770 (setgid folder plus a default ACL), so a worktree made
with `git worktree add` has `deploy/postgres/initdb.d` as `drwxrws---`. The Postgres container runs as another user, cannot
list `/docker-entrypoint-initdb.d/`, exits with code 2, and `acceptance-up.sh` ends with "the database did not become ready
in 90 s". The main checkout is older and has 775.

Fix in the worktree, before the first start: `chmod -R o+rX deploy` (git tracks only the execute bit, so nothing shows as
changed), then `scripts/dev/acceptance-down.sh && scripts/dev/acceptance-up.sh`.

In `tests/run.sh --profile core` the same cause shows as "password authentication failed for user sunnycloud_migrator"
(the roles are never made). For every stack, not only the acceptance one, right after creating a worktree, make it like the main checkout (git records only the execute bit, so nothing shows in
`git status`):

```bash
W=/develop/zxsanny/<worktree>
find "$W" \( -path "$W/src/target" -o -name node_modules -o -path "$W/.git" \) -prune -o -print0 | xargs -0 setfacl -k
find "$W" \( -path "$W/src/target" -o -name node_modules -o -path "$W/.git" \) -prune -o -print0 | xargs -0 chmod o+rX
```

`setfacl -k` drops the inherited default ACL, so files the run creates later (`e2e-results/`) are readable too.
