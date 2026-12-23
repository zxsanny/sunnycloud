---
loop: 8
branch: loop/8-replace-published-mvp-secrets
---
# Problem: the secrets whose encrypted copies are public

## Problem
`deploy/vault/mvp/*.sops` is in the public GitHub repository `zxsanny/sunnycloud`, encrypted to two age X25519 keys
(owner decision D15, 2026-11-29: "This public repo"). Whoever copied it can read every value if one of the two age keys
ever leaks, or once X25519 is broken. A new encryption does not help: the old copies stay in the history. Only a secret
that is no longer in use is safe.

Found on 2026-12-19 (names only):
- rig (`drive.zxsanny.com`) makes its own master key, database passwords, worker token and share grant key
  (`deploy/rig/rig-secrets.sh`), so those published values are not used by the live site.
- Two published secrets are in use on rig: the Google OIDC client secret (carried over on 2026-12-02,
  `_docs/04_deploy/rig_runbook.md:3`) and the Sign in with Apple key `apple_p8` (live since 2026-12-14, runbook line 119).
- The zxstation MVP stack is stopped, but its data is still on disk: the `sunnycloud-mvp_pgdata` volume and
  `/develop/zxsanny/sunnycloud-data/blobs` (190 MB), whose file keys are wrapped by the published `master_key`.
- `rig-secrets.sh` never overwrites a secret file that has content, so it has no way to put a replaced secret in place.

## Outcome
Every secret published this way is either replaced or known to be out of use, and how new ones are kept is written down.
The owner decided on 2026-12-23 that they stay encrypted in this public repository (decisions.md S1).

## Code sections
`.sops.yaml`, `deploy/vault/mvp/`, `scripts/dev/secrets-*.sh`, `deploy/rig/rig-secrets.sh`, `deploy/rig/rig-deploy.sh`,
`_docs/04_deploy/mvp_runbook.md`, `_docs/04_deploy/rig_runbook.md`, `_docs/00_problem/security_approach.md`.

## Acceptance checks
1. A list names each published secret, where it is used, and whether it is replaced or out of use.
2. rig can take a replaced Google client secret and a replaced Apple key without a fresh install, and prints names only.
3. Google's token endpoint accepts the new client secret and refuses the old one. For Apple a real sign-in is
   the check: its token endpoint gives a wrong key the same answer (tried 2026-12-23).
4. The zxstation MVP data is either deleted or rewrapped under a master key that was never published.

## Needs
- A new client secret for the Google OAuth client of drive.zxsanny.com (Google Cloud console), and the old one disabled
  after the switch (operator).
- A new Sign in with Apple key, and the old one revoked after the switch (operator).
- Whether the zxstation MVP data is still needed (operator).

## Constraints
- No secret value in chat, logs or commit messages.
