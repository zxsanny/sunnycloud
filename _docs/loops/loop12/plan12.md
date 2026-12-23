# Autodev Loop Plan — Loop 12

loop: 12
kind: product
confirmed: true
branch: dev
ship: false
origin: ci

Work: AZ-4730, the CI watchdog counts processor time (2 points), from queue item `settings-release-build-is-cut-off`.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 2 points |
| implement | 10 | Implement | yes | AZ-4730 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | the watchdog's fast check (no other code changed) |
| test-spec-sync | 12 | Test-Spec Sync | no | no product test scenario changes |
| update-docs | 13 | Update Docs | yes | `scripts/ci/README.md`, `deployment/ci_cd_pipeline.md` |
| security | 14 | Security Audit | yes | `lite` |
| performance | 15 | Performance Test | no | none |
| local-deploy | — | Local deploy | yes | no deployable change: the smoke is the script run |
| smoke | — | Smoke | yes | `smoke12.md` script |
| deploy | 16 | Deploy | no | not a ship loop |
| release | 16.5 | Release | no | |
| migration | 16.7 | Cutover | no | |
| retrospective | 17 | Retrospective | no | routine |

## Needs
none
