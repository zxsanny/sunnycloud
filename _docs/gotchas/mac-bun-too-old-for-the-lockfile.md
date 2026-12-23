---
title: The Mac's bun (1.3.14) cannot read src/web/bun.lock; CI pins bun 1.4.5, and the project installer is Linux only
applies_when: running the web legs (bun install, lint, typecheck, vitest, web-ci.sh) on the Mac
source: 2026-12-20, loop 10, batch 282 (AZ-4725), `bun install --frozen-lockfile` in src/web
---

`src/web/bun.lock` is lockfile format 2, written by the bun CI pins (`BUN_VERSION=1.4.5` in
`scripts/ci/install-tools.sh`). The Mac's own bun, `~/.bun/bin/bun` 1.3.14, stops with
`UnknownLockfileVersion: failed to parse lockfile` and then `lockfile had changes, but lockfile is frozen`, so
`src/web/node_modules` cannot be installed and no web test, lint or typecheck runs. `bunx <tool>` still works (it
installs into its own cache) but is not the project's environment.

`scripts/ci/install-tools.sh` installs only on Linux x86_64 (it refuses other platforms), so it cannot put the pinned
bun in a scratch folder here. The web legs run on zxstation (see ci-parity-tools-are-not-on-the-default-path.md) or
in GitHub CI. Never run `bun install` without `--frozen-lockfile` with the old bun: it rewrites the lockfile in the
old format.

Fix on the Mac (the owner's call, it changes the machine's own bun): `bun upgrade` to 1.4.5 or later.
