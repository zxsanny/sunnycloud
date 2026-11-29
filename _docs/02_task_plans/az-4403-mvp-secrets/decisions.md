# AZ-4403 decisions

## Asked

### D15: where the encrypted MVP secrets live

**Needs attention because**: it is hard to undo (a ciphertext pushed to a public repository stays public) and it concerns the one key every stored file depends on (ADR-006).
**Came up in**: operator request 2026-11-29 ("I think we can utilize archangel's approach and have vault encrypted in repository with keys").
**Decision**: the MVP's secrets (`master_key`, database passwords and URLs, worker token, share-grant key, OIDC client, ACME e-mail, `mvp.env`) exist once, in the git-ignored `secrets-dev/` on zxstation (`scripts/dev/mvp-secrets.sh:37-53`). They will be kept encrypted with SOPS + age as in Archangel. Where do the encrypted files live?

**Evidence**
- This repository is public (`gh repo view zxsanny/sunnycloud --json visibility`: PUBLIC); Archangel's remote is the owner's private Forgejo (`git -C /develop/archangel remote -v`), and its design treats every clone as a copy of the vault (`/develop/archangel/_docs/devops/secrets_design.md:40`).
- This project's rules: secrets never enter git (`_docs/02_document/deployment/environment_strategy.md:100`); the master key is never in the same repository as the data backups (`:105`); two independent copies (`:106`); after a rotation every key an older backup needs is kept (`:108`).
- Today: one copy of the master key, on the data disk, no backup (`_docs/04_deploy/mvp_exposure_review.md:67`, `:78`).
- `sops` and `age` are installed on zxstation (`~/.local/bin`) and its age key exists; Archangel's `.sops.yaml:8-9` holds the laptop and zxstation public keys.

| | A: a private repository on the owner's Forgejo (for example `zxsanny/sunnycloud-ops`) | B: an encrypted folder in this public repository |
|---|---|---|
| What changes | one more repository; zxstation clones it read-only; the scripts in this repository read from that clone | one folder here; nothing else to clone |
| Reversible | yes: the repository can be deleted, copies live only on the owner's machines | no: forks, clones and archives keep the ciphertext; only a key rotation helps, and the old key stays needed for older backups |
| If it is wrong | an extra clone step | if one age key ever leaks, every file of the MVP can be read, for good; every operator who clones the product gets the owner's encrypted secrets |
| Standard | SOPS + age in a private repository (Archangel's exact setup) | SOPS + age in a public repository: done by some projects, but it breaks this project's rule at `environment_strategy.md:100` |
| Cost | the owner creates the repository (or gives an agent a token); a read-only deploy key for zxstation | none beyond the work itself |
| Automation | after setup, `mvp-up.sh` installs by itself | the same |

**Simplest alternative**: B without `master_key` (only the less critical values public). Lost because it still breaks `:100` and leaves the master key with no second copy in git.

**Recommendation**: A: it keeps the owner's approach and tools, can be undone, and keeps this project's own rule; the master key's independent second copy (password manager and paper) is needed either way.
**Second opinion**: same: an independent agent chose a private Forgejo repository, the laptop and zxstation keys only, no key in CI, and a password-manager and paper copy of the master key; it also found that `environment_strategy.md:133` still calls `secrets-dev/` throw-away and that the database and blobs have no off-disk backup.
**Outcome**: decided 2026-11-29 by the operator: B, an encrypted folder in this public repository (`deploy/vault/mvp/`), recipients the laptop and zxstation age keys. The operator chose it after the recommendation of A and the note that a pushed ciphertext cannot be withdrawn.
