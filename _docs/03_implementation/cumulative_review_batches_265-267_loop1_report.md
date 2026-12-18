# Cumulative Code Review

**Batches**: 265-267 (AZ-4521 part 6: the component test; AZ-4517: the completeness check, the image, compose, unit and installer) | **Date**: 2026-12-18 | **Verdict**: PASS

## Findings

None open. The batch reviews fixed seven (the replica URL, the check that sealed a new bundle, the leaked slot, and four in the installer).

## Checked across the batches

- **What the installer runs is what the test ran**: the image runs `sunnycloud data-server run` with the defaults the component test's composition uses (`data_server_root` is the mount target, `data_server_pg_bin` is the image's PostgreSQL 18 folder, checked in the image); the installer sets only the main address, the volume and the space.
- **The check reads only, end to end**: `data-server check` reads the key and state folders and calls `GET /api/v1/data-server/readiness`, which reads the newest key's gate; no bundle is sealed and no password staged.
- **Exit codes line up**: revoked, not enrolled and a refused join exit 2 (`Exit::Failed`), which the unit does not restart; a crash restarts after a minute.
- **Nothing written on an unmounted disk**: the unit asserts the mount point, and compose never creates a missing bind source.
- **No secret in a log or in git**: the join code is read without echo, written 0600 for the container user and removed by the first start; the env files hold no secret.

## Left

The manual checks of `_docs/04_deploy/data_server_install.md` §4 wait for the D10 root steps on zxstation.
