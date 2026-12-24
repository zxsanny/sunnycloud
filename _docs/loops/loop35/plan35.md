# Autodev Loop Plan — Loop 35

loop: 35
kind: product
confirmed: true
branch: dev
ship: false

Queue item: AZ-4791, files up to 500 GiB. The owner decided D77 on 2026-12-24: save only the changed pieces of the progress.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| implement | 10 | Implement | yes | one task |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | AC-4 |
| update-docs | 13 | Update Docs | yes | contracts, data model |
| security | 14 | Security Audit | yes | larger request bodies |
| performance | 15 | Performance Test | yes | database log per saved progress |
| local-deploy | — | Local deploy | yes | a test stack of its own |
| smoke | — | Smoke | yes | a large upload over a server crash |
| deploy | 16 | Deploy | no | not asked for |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | runs with the next release; open uploads are carried over |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation
One batch: AZ-4791.
