# Design decisions: replace-published-mvp-secrets (loop 8)

Ids are local to this loop (S1, S2) so they cannot collide with the project's D-numbers, which other sessions are
adding at the same time.

## Applied without asking

None.

## Asked

### S1: Where secrets are kept from now on

**Needs attention because**: it is about keys and secrets (always asked), and every option except the first reverses
the owner's decision D15 (2026-11-29), which the owner confirmed again on 2026-12-14.
**Came up in**: `/problem` of loop 8, the queue item's outcome "the way new ones are kept is decided".
**Decision**: the MVP secrets are kept SOPS + age encrypted in the public repository (`deploy/vault/mvp/`). Anyone who
copied that ciphertext can read it if one of the two age keys leaks (they are shared with the Archangel project) or once
X25519 is broken. Two published secrets are in use on rig (the Google client secret and the Apple key), so they must
be replaced. The new values need a home.

**Evidence**:
- D15 chose the public repo against the recommended private repo: `_docs/OPERATOR_TODO.md:58`, card
  `_docs/02_task_plans/az-4403-mvp-secrets/decisions.md`; owner again on 2026-12-14: `_docs/FRICTION.md:47`.
- The project rule "never from git": `_docs/00_problem/security_approach.md:12`; D15 is written down as its one
  exception: `_docs/02_document/deployment/environment_strategy.md:108`.
- rig makes its own master key, database passwords, worker token and share grant key: `deploy/rig/rig-secrets.sh`;
  only the Google client id and secret were carried over: `_docs/04_deploy/rig_runbook.md:3`; Apple key live since
  2026-12-14: `rig_runbook.md:119`.
- The master key of rig has a second copy with the owner (N2): `rig_runbook.md:108`.
- Forgejo runs on rig itself: `rig_runbook.md:5`.
- Consumers of the vault: `scripts/dev/mvp-up.sh`, `scripts/dev/secrets-{lib,install,put,check,rekey}.sh`,
  `.github/workflows/ci.yml` (the `secrets-check` step), `_docs/04_deploy/ci_cd_pipeline.md`,
  `_docs/04_deploy/mvp_runbook.md`, `_docs/04_deploy/rig_runbook.md:47,124`. No product test depends on it.

| | A: keep the public vault | B: private Forgejo repo with SOPS | C: no store in git: rig plus the password manager |
|---|---|---|---|
| Reversible | yes | yes | yes: a store can be added again |
| If it is wrong | leak: every new value adds ciphertext to the public history for good | outage of the store when rig is lost (Forgejo runs there); clones elsewhere survive | outage: if rig is lost and a password-manager entry is missing, the value is issued again in the provider console |
| Standard | existing mechanism (D15) | the owner's Archangel setup | the project's own rule (`security_approach.md:12`) and `rig-secrets.sh` |
| Critical resource | none named | none named | none named |
| Automation | `secrets-put.sh`, then `rig-deploy.sh replace-secrets` | a second repository, its clone on zxstation, the same scripts | manual: save the new value in the password manager, then `rig-deploy.sh replace-secrets` |

**Simplest alternative**: A, which only rotates the two secrets in use. It lost because each rotation puts new
harvestable ciphertext in the public history, which is the problem this item exists to end.

**What goes wrong → what happens**

| who or what is wrong | A | B | C |
|---|---|---|---|
| An age key leaks (also through Archangel) | every current and past value in the public repo opens | values in the private repo open for whoever also has the repo | nothing in git to open |
| rig's disk is lost | values restored from the repo | the Forgejo copy is lost with rig; a clone on zxstation survives | rig makes new generated secrets; the operator re-enters the Google secret and Apple key from the password manager; the master key comes from the owner's second copy (same under every option) |
| The operator forgets to save a new value | it is in the repo | it is in the repo | issued again in the provider console (minutes) |

**Recommendation**: C. It is the only option that does not leak, and among the two that do not, it is the simpler
one: no second repository, keys or scripts for about two values the consoles can issue again.
**Second opinion**: an independent agent (Opus, read-only) chose C, with B as runner-up: **agrees**.
**Outcome**: A, owner 2026-12-23 (chat): "sops + age implementation", then "Keep it public". The recommendation was a
private repository. D15 stands: new values are encrypted into `deploy/vault/mvp/` in this public repository. Accepted
with it: every new value leaves a permanent public ciphertext, readable by whoever gets one of the two age keys.
**Flagged**: yes, revisit-security

### S2: The stopped zxstation MVP's data

**Needs attention because**: deleting data cannot be undone, and keeping it keeps file keys wrapped by a published
master key.
**Decision**: the MVP stack on zxstation is stopped (the live site moved to rig on 2026-12-02). Its database volume
`sunnycloud-mvp_pgdata` and `/develop/zxsanny/sunnycloud-data/blobs` (190 MB) are still on disk, and their file keys are
wrapped by the published `master_key`.

| | A: delete it | B: keep it, rewrap under a new master key | C: keep it as it is for now |
|---|---|---|---|
| Reversible | no | yes | yes |
| If it is wrong | data loss of whatever was only there | nothing | leak, for someone who gets a copy of the disk and the published key |
| Automation | one command (`mvp-down.sh` is already done; remove the volume and the blobs folder) | the MVP stack up again, `sunnycloud admin rewrap`, down again | none |

**Evidence (2026-12-23)**: the blobs folder holds 6 files (190 MB), all written on 2026-11-20 and 2026-11-21; no
container of the stack exists; the volume `sunnycloud-mvp_pgdata` was not opened (which files these are: not verified).

**Recommendation**: A if nothing on it is still needed, B otherwise; only the owner knows which.
**Second opinion**: not run (the choice turns on a fact only the owner has: whether the data is still needed).
**Outcome**: A (owner, 2026-12-23). Read from a copy first: one account (the owner), 4 files of 2026-11-21 (a JSON, two PDFs, a Drive download zip). The blobs and the volume are deleted; its logs, web build and caddy volumes hold no files of users and stay.
**Flagged**: no
