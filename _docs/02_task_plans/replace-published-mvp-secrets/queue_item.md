---
kind: queue-item
order: 500
source: operator question, 2026-12-16 (chat, "post-quantum safe encryption"); finding I7 of infrastructure_review.md
origin: agent
depends_on: []
status: claimed
loop: 8
branch: loop/8-replace-published-mvp-secrets
blocked_on:
created: 2026-12-16
scanned: 2026-12-19
---
# Replace the secrets whose encrypted copies are public

## Problem
`deploy/vault/mvp/*.sops` is in a public GitHub repository, encrypted to two age X25519 keys. Whoever copies it now can
read it if one of the two keys ever leaks, or once quantum computers break X25519. Encrypting again does not help: the
old copies stay in the history. Only a secret that is no longer in use is safe.

rig makes its own master key and database passwords (`deploy/rig/rig-secrets.sh`). The Google client secret was carried
over to rig on 2026-12-02, so that one is in use and published.

## Outcome
Every secret published this way is either replaced or known to be out of use, and the way new ones are kept is decided.

## Code sections
`.sops.yaml`, `deploy/vault/mvp/`, `scripts/dev/secrets-*.sh`, `_docs/04_deploy/mvp_runbook.md`,
`_docs/00_problem/security_approach.md` (says "never from git", against D15).

## Acceptance checks
A list names each published secret and whether it is replaced or unused. Sign-in with Google works with the new client
secret, and the old one is refused.

## Needs
A new client secret from the Google Cloud console (operator). Whether the zxstation MVP data is still needed; if it is,
its master key is replaced with `sunnycloud admin rewrap`, which does not change the files' own keys (R22).

## Constraints
- No secret value in chat, logs or commit messages.
