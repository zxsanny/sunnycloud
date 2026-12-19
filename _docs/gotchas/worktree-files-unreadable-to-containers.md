---
title: A new worktree under /develop/zxsanny is unreadable to containers; give others read access before a stack run
applies_when: a compose, e2e or acceptance stack started from a worktree fails with "Permission denied" on a mounted repo path, or "password authentication failed for user sunnycloud_migrator"
source: loop 4 / 2026-12-18, AZ-4704 local deploy and black-box run
---

`/develop/zxsanny` carries a default ACL with `other::---` (`getfacl /develop/zxsanny`). A worktree created there
inherits it: files are `660`/`770`, while the main checkout (created before the ACL) is `664`/`775`. Containers that bind
mount repo paths run as their own user and cannot read them. Postgres skips `deploy/postgres/initdb.d` ("ls: cannot open
directory '/docker-entrypoint-initdb.d/': Permission denied"): the acceptance database container exits, and in
`tests/run.sh --profile core` the roles are never made, so the schema step fails with "password authentication failed for
user sunnycloud_migrator". It cost two failed runs.

Right after creating a worktree, make it like the main checkout (git records only the execute bit, so nothing shows in
`git status`):

```bash
W=/develop/zxsanny/<worktree>
find "$W" \( -path "$W/src/target" -o -name node_modules -o -path "$W/.git" \) -prune -o -print0 | xargs -0 setfacl -k
find "$W" \( -path "$W/src/target" -o -name node_modules -o -path "$W/.git" \) -prune -o -print0 | xargs -0 chmod o+rX
```

`setfacl -k` drops the inherited default ACL, so files the run creates later (`e2e-results/`) are readable too.
