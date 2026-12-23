# Autodev Loop Plan — Loop 31

loop: 31
kind: product
confirmed: true
branch: loop/31-vault-upload-progress
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 3 and 5 points |
| implement | 10 | Implement | yes | AZ-4778, AZ-4779 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | the name limit changes |
| update-docs | 13 | Update Docs | yes | vault format, names, tree, component 16 |
| security | 14 | Security Audit | yes | full: a cryptographic format and a migration |
| performance | 15 | Performance Test | no | no performance requirement |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | always |
| deploy | 16 | Deploy | no | not asked for |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | an additive check only |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| decision D73 | AZ-4779 | owner answered: B, every new name | met 2026-12-23 |
