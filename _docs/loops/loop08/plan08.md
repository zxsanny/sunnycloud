# Autodev Loop Plan — Loop 8

loop: 8
kind: product
confirmed: true
branch: loop/8-replace-published-mvp-secrets
ship: false   # no release: the live change is `replace-secrets`, run only on the owner's word

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 3 points |
| implement | 10 | Implement | yes | AZ-4760 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | shellcheck, stand-in runs, `check-pinning.sh`, `secrets-check.sh`; the identity tests for the provider name Google (owner, 2026-12-23) |
| test-spec-sync | 12 | Test-Spec Sync | no | no product scenario changes |
| update-docs | 13 | Update Docs | no | the runbooks are part of the task |
| security | 14 | Security Audit | yes | `full`: secrets and `deploy/**`, a revisit-security row |
| performance | 15 | Performance Test | no | no performance criterion |
| local-deploy | — | Local deploy | yes | |
| smoke | — | Smoke | yes | the sign-ins need the owner |
| deploy | 16 | Deploy | no | |
| release | 16.5 | Release | no | |
| migration | 16.7 | Cutover | no | |
| retrospective | 17 | Retrospective | no | no incident |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| `secrets-dev/provider_oidc_client_secret.new` | AC-5 | `google-secret-probe.sh` says accepted | ok 2026-12-23 |
| `secrets-dev/apple_p8.new` and its Key ID | AC-5 | `openssl pkey` reads it | ok 2026-12-23 |
| The owner's word to change the live site, then two sign-ins | AC-5 | chat | Google ok 2026-12-23 (seen in the database); Apple ok 2026-12-23 08:32 UTC (identity linked, seen in the database) |
| The old Google secret disabled, the old Apple key revoked | AC-5 | `google-secret-probe.sh` with the old value says refused; Apple: the owner's word | ok 2026-12-23 (Google refused 12 of 12; Apple revoked, the owner's word) |
| Decision S2: the old MVP's data | AC-6 | chat | ok 2026-12-23: delete; blobs and volume `sunnycloud-mvp_pgdata` deleted |
