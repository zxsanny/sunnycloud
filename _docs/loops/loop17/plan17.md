# Autodev Loop Plan — Loop 17

loop: 17
kind: product
confirmed: true
branch: loop/17-multiple-shared-vaults
ship: false
origin: operator

Work: AZ-4754, several vaults per person, each shared on its own (5 points).

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| implement | 10 | Implement | yes | AZ-4754 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | a new acceptance criterion |
| update-docs | 13 | Update Docs | yes | contracts, data model, ADR-024 |
| security | 14 | Security Audit | yes | `full`: vault keys and what a browser trusts |
| performance | 15 | Performance Test | no | no AC with a number |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | two vaults, one shared, in a real browser |
| deploy | 16 | Deploy | no | not a ship loop |
| retrospective | 17 | Retrospective | no | routine |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| The owner's word on V4 | the first meeting with a new vault | `multiple-shared-vaults/decisions.md` | answered 2026-12-22: open without asking |

## Implementation
[AZ-4754] A person has several vaults. The Vaults page lists them with the ones shared with them, makes new ones and shares each. Every vault has its own address and passphrase, and leaving it locks it. The browser remembers each vault on its own and still refuses a swapped or older one.
