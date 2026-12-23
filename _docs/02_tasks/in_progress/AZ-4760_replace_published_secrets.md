---
loop: 8
branch: loop/8-replace-published-mvp-secrets
---
# Replace the live secrets whose encrypted copies are public

**Task**: AZ-4760_replace_published_secrets
**Name**: Replace published secrets
**Description**: Give rig a way to take a new Google client secret and a new Apple key, list what was published, and replace the two that are in use
**Complexity**: 3 points
**Dependencies**: AZ-4403
**Component**: Bootstrap (deployment, `deploy/rig/`, `scripts/dev/`)
**Tracker**: AZ-4760
**Epic**: AZ-3621 (E-00)

## Problem
`_docs/02_task_plans/replace-published-mvp-secrets/problem.md`; decisions S1 and S2 in `decisions.md` beside it.

## Scope
### Included
- `rig-deploy.sh replace-secrets` and `rig-secrets.sh --replace`; `scripts/dev/google-secret-probe.sh`; `_docs/04_deploy/secrets.md`.
- The replacement on the live site, after the owner has made the new values and said to go.
- The old MVP's data, as decision S2 says.
### Excluded
- Moving the store out of the public repository (S1: the owner keeps it here).
- New age keys used only by this project, a passphrase on them (finding I7 of `infrastructure_review.md`).

## Acceptance Criteria
**AC-1**: `secrets.md` names each published secret, where it is used and its state.
**AC-2**: Given values in use on rig, when `replace-secrets` runs with new ones, then only those change, names only are printed, and the api is recreated, healthy and probed.
**AC-3**: Given a blank secret, a file that is not a private key, or an Apple key without its Key ID, then nothing changes and the api is not recreated.
**AC-4**: Given a lost connection, then no uploaded value stays on rig, or the error names the folder to delete.
**AC-5**: On the live site sign-in works with the new Google secret and the new Apple key; Google refuses the old secret; the old Apple key is revoked. Both sign-ins are seen in `identities.last_login_at`.
**AC-6**: The old MVP's data is deleted, or rewrapped under a key that was never published.

## Tests
AC-2 to AC-4 were run by hand against a stand-in for rig (a local folder, fake `ssh`, `docker` and `curl`). No automated
tests: the owner wants none for deploy scripts (2026-12-02, AZ-4457).

## Flagged concerns
| Concern | Owner | Status | Severity |
|---------|-------|--------|----------|
| revisit-security: new values are published as ciphertext again; one leaked age key opens all of them (S1) | owner | accepted-risk 2026-12-23 | High |
