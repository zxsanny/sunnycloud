# MVP secrets kept encrypted (SOPS + age) with a second master-key copy

**Task**: AZ-4403_mvp_secrets_sops_age
**Name**: MVP secrets store
**Description**: Keep the MVP's own secrets encrypted with SOPS + age (the owner's Archangel design), restore them onto zxstation with one script before `mvp-up`, and keep a second independent copy of the blob master key
**Complexity**: 5 points
**Dependencies**: None; owner decision D15 (where the encrypted files live) before AC-1
**Component**: Bootstrap (deployment, `scripts/dev/`, owner E-00 per module-layout "Repository-level paths")
**Tracker**: AZ-4403
**Epic**: AZ-3621 (E-00)
**Ref**: operator request 2026-11-29 ("I think we can utilize archangel's approach and have vault encrypted in repository with keys")

## Dependencies

### Document Dependencies
- `_docs/02_document/deployment/environment_strategy.md` — handling rules (line 100: secrets never enter git), master key rules (lines 104-108: separate from backups, two independent copies, keep old keys after a rotation), the Secrets row of the environment table (line 133).
- `_docs/04_deploy/mvp_exposure_review.md` — lines 65, 67, 78: one copy of the master key, on the data disk, no backup.
- `_docs/04_deploy/mvp_runbook.md` — how the MVP starts (`scripts/dev/mvp-up.sh`, `scripts/dev/mvp-secrets.sh`).
- Archangel's design, read-only: `/develop/archangel/_docs/devops/secrets_design.md`, `secrets_setup_guide.md`, `secrets_recreate.md`, `.sops.yaml`, `scripts/devops/secrets-*.sh`.

## Problem

`scripts/dev/mvp-secrets.sh` creates the MVP's secrets once in the git-ignored `secrets-dev/` on zxstation: `master_key`, `postgres_password`, `db_api_url`, `db_migrator_url`, `worker_api_token`, `share_grant_key`, `provider_oidc_client_secret`, `oidc_client_id`, `acme_email`, and `mvp.env` (which also holds the allowlisted e-mail address). They exist nowhere else. `master_key` wraps every stored file's key (ADR-006): if zxstation's disk dies, every file on drive.zxsanny.com is lost, and the database passwords must match the roles the init script created from these files. The project's own rule asks for two independent copies of the master key (environment_strategy.md:106); today there is one.

The owner proposed Archangel's approach: SOPS + age, encrypted files committed in a repository, per-machine age keys. Archangel's remote is a private Forgejo; this repository is public on GitHub, and `environment_strategy.md:100` says secrets never enter git. A ciphertext pushed to a public repository cannot be taken back (forks, clones, archives), and the master key cannot be rotated without keeping the old one for older backups (environment_strategy.md:108).

## Outcome

- The MVP secrets, encrypted with SOPS + age for the laptop and zxstation keys (the public keys of Archangel's `.sops.yaml`), in the place D15 chooses.
- `secrets-install.sh mvp` writes them into `secrets-dev/` with today's modes, only files whose content changed; `mvp-up.sh` runs it before `mvp-secrets.sh`, which then only fills in what is missing.
- `secrets-put.sh` (encrypt a runtime file into the store) and `secrets-check.sh` (names only: every manifest name is in the store, every stored file carries SOPS metadata, nothing decrypts).
- A manifest of names (no values): owner, consumer, how to recreate.
- A second, independent copy of the master key outside git (owner: password manager and paper), recorded as done in the runbook.
- `environment_strategy.md` line 100 and the Secrets row (line 133) say what is now true; the runbook has the restore drill.

## Scope

### Included
- The SOPS config, the encrypted store, the three scripts, the manifest, the `mvp-up.sh` step, the docs.
- A one-time import of the current files: encrypt, decrypt each back and compare byte for byte without printing (`cmp`), then commit the encrypted copies; the plain files stay where they are.
- A restore drill on a scratch directory: a fresh clone of the store plus the zxstation key rebuilds identical files.

### Excluded
- Database and blob backups off the zxstation disk (the other half of disaster recovery; `deployment_procedures.md:71-72`): a separate task, which must not store the key next to the backups (environment_strategy.md:105).
- CI secrets (CI uses throw-away keys per run, environment_strategy.md:109) and the updater signing keys (offline, environment_strategy.md:97).
- `master_key_file` (a path, rebuilt by `mvp-secrets.sh`) and the one-time setup token.
- Running the MVP as a separate user (the shared-user risk of `mvp_exposure_review.md:65`): noted, not done here.

## Acceptance Criteria

**AC-1: Every MVP secret is stored encrypted**
Given the files of `secrets-dev/` listed in the manifest
When `secrets-check.sh` runs
Then every manifest name exists in the store, every stored file carries SOPS metadata with exactly the laptop and zxstation recipients, and no plain value is in any tracked file of this repository (the repository's secret scan passes)

**AC-2: Install restores identical files**
Given a scratch directory and the zxstation key
When `secrets-install.sh mvp` writes into it
Then each file equals the live one byte for byte (`cmp`, nothing printed), modes match `mvp-secrets.sh`, and a second run changes nothing

**AC-3: The MVP starts from the store**
Given `mvp-up.sh` with the install step
When it runs on zxstation
Then the stack starts as before (the runbook's health checks pass) and `mvp-secrets.sh` creates nothing new

**AC-4: The master key has a second independent copy**
Given the owner's password manager and a paper copy
When the runbook's recovery section is read
Then it says where the second copy is (names only) and how to restore with only the laptop key, and the owner has confirmed the copy exists

## Constraints

- No secret value is printed, logged, put on a command line or written to chat; scripts read files and write files (mode 600 or the mode `mvp-secrets.sh` uses).
- Never touch the running `sunnycloud-mvp-*` containers except through `mvp-up.sh` as the runbook says.
- Nothing encrypted goes to a public remote unless D15 says so.

## Risks & Mitigation

**Risk 1: a public ciphertext of the master key**
- *Risk*: once pushed to the public GitHub repository, the encrypted master key stays public forever; a leaked laptop or zxstation key years later opens every file of the MVP, and the old key must be kept for older backups.
- *Mitigation*: owner decision D15 before AC-1; the default is a private repository.

**Risk 2: one machine key opens two projects**
- *Risk*: zxstation's age key also opens every Archangel scope, and the MVP's processes, including the decoder that parses hostile media, run as the user who owns it (`mvp_exposure_review.md:65`).
- *Mitigation*: recorded; finishing the decoder containment or running the MVP as its own user is a separate task.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| D15: encrypted files in a private repository on the owner's Forgejo, or under `vault/` in this public repository | owner | decided 2026-11-29: this public repository, `deploy/vault/mvp/` | High |
| The second copy of the master key can only be made by the owner | owner | done 2026-12-03 for the live (rig) key | High |
| No backup of the database and blobs off the zxstation disk | owner (where backups go) | open | High |

## Status (2026-11-29)

Done except AC-4: owner decision D15 B (this public repository). `.sops.yaml` (laptop and zxstation keys),
`deploy/vault/mvp/` with `MANIFEST` and 10 encrypted files, `scripts/dev/secrets-{put,install,check,rekey}.sh` (and
`secrets-lib.sh`), `mvp-up.sh` installs missing files first. AC-1 PASS (`secrets-check.sh`: 10 names, 10 stored,
0 problems; gitleaks: no leaks; also in the CI supply-chain job). AC-2 PASS (install into a scratch folder: 10 files
byte-identical, modes equal; second run 0 written). AC-3 partly: the install against the live `secrets-dev/` wrote
nothing and changed no name, mode or timestamp; a full `mvp-up.sh` restart of the live MVP was not run (operator's step).
AC-4 open: need N2 (the owner's offline copy of the master key). The ciphertext becomes public at the next push of `dev`.

2026-12-03: N2 closed. The owner confirmed the second copy of the live key, which since the 2026-12-02 move is rig's
(`rig_runbook.md`), not the zxstation key held in the encrypted store. Left: the AC-3 restart on zxstation.

2026-12-03: **closed by the owner ("Waive and close"). AC-3 waived**: its restart of the zxstation MVP with `mvp-up.sh`
was never run; the live site has run on rig since 2026-12-02, so that restart no longer shows anything about it. Not
covered by this task: no backup of rig's database and blobs outside rig is recorded (need N6, `_docs/OPERATOR_TODO.md`).
