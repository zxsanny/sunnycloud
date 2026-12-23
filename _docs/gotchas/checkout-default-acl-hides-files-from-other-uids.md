---
title: The checkout carries a default ACL (other::---); a file created in it is unreadable for any other uid, also through a bind mount
applies_when: a container of the test stack (a uid other than yours, e.g. FD as 10003) reads or writes files in a bind-mounted folder of the checkout (e2e-results/...), or a new file shows mode 0660 / 0770
source: 2026-11-26, batch 129: FD could not read its script in e2e-results/fd/interactive, its record stayed empty
---

`getfacl /develop/zxsanny/sunnycloud` shows `default:user::rwx default:group::rwx default:other::---`, so every file or folder
created anywhere in the checkout inherits no access for "other": files come out 0660, folders 0770, whatever the
umask or `chmod` of the parent. A container that runs as another uid (the decoders and FD as 10003, the worker as
10002) is "other" for those files: it cannot read a file the consumer or the host wrote, and the consumer cannot read
what it wrote.

Images are not affected: `tests/consumer/Dockerfile` runs `chmod -R a+rX` after its `COPY`, and the other images build
from a context, not a mount. A bind-mounted folder that another uid must use needs its default ACL removed:
`setfacl -k -b <dir>` (tests/run.sh does this for `e2e-results/fd/<lane>` in the h2 profile). CI runners have no such ACL,
so a test that passes there can still fail here.

Also a single bind-mounted file (2026-11-29, AZ-4021): a new `deploy/compose/Caddyfile` came out 0660, and the test
stack's caddy container (`cap_drop: ALL`, so no `DAC_OVERRIDE`) exited 1 with "open /etc/caddy/Caddyfile: permission
denied". `chmod 644` on the file fixes it here; git records only 644 or 755, so a fresh clone is fine.

And image builds (2026-11-29, AZ-3935): `src/web/public/favicon.svg` is 0660 in the checkout, Vite copies the mode
into `dist/`, and the api image's user could not read it (the API refused to start on the bundle). The web stage of
`deploy/docker/api.Dockerfile` runs `chmod -R a+rX,go-w dist`, and `deploy/tests/check-images.sh` checks that every
bundle file is world-readable.

A linked worktree inherits the same ACL (2026-12-14, AZ-4635): `scripts/dev/acceptance-up.sh` run from one fails with
"the database did not become ready in 90 s" (`ls: cannot open directory '/docker-entrypoint-initdb.d/'` in
`docker logs sunnycloud-acc-db`). `chmod o+rx deploy/postgres/initdb.d deploy/postgres/initdb.d/10-roles.sh`.

The test stack too (2026-12-17, AZ-4027): `tests/run.sh` from a new worktree ends with "db not healthy after 120 s (last status:
unhealthy)", for the same folder, and takes the container with its log away. Once per worktree: `chmod -R o+rX deploy tests`.
The main checkout too (2026-12-19, AZ-4715): a rebase on 2026-12-18 rewrote `deploy/postgres/initdb.d/*` as 0770/0660 and `tests/run.sh --profile web` stopped on "10-roles.sh: Permission denied". Same `chmod -R o+rX deploy tests` after any checkout that rewrites those files.
