# Autodev Loop Plan — Loop 34

loop: 34
kind: product
confirmed: true
branch: dev
ship: false

Queue item: file version history (owner, 2026-12-03). Design approved by the owner on 2026-12-24 (D74, D75).

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | yes | epic AZ-4790 into AZ-4792 to AZ-4796 |
| implement | 10 | Implement | yes | tree, HTTP, web |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | AC-99, AC-100 |
| update-docs | 13 | Update Docs | yes | ADR-026, contracts, criteria |
| security | 14 | Security Audit | yes | who may read old content |
| performance | 15 | Performance Test | no | one indexed query per page |
| local-deploy | — | Local deploy | yes | a test stack of its own |
| smoke | — | Smoke | yes | two people, real server |
| deploy | 16 | Deploy | no | not asked for |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | no table changes |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation
One batch: AZ-4792, AZ-4793, AZ-4794, AZ-4795. AZ-4796 closed without code (D76).
