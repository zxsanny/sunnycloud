# Autodev Loop Plan — Loop 42

loop: 42
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | split into four tasks by hand (3 + 5 + 5 + 3 points) |
| implement | 10 | Implement | yes | AZ-4844 to AZ-4847 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the full suite on rig, 24 threads |
| test-spec-sync | 12 | Test-Spec Sync | yes | the admin criteria |
| update-docs | 13 | Update Docs | yes | contracts, data model, observability |
| security | 14 | Security Audit | yes | admins see and delete other people |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | without the sandbox (N29) |
| smoke | - | Smoke | yes | a real browser, admin and person |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation

| batch | tasks | status |
|-------|-------|--------|
| 1 | AZ-4844, AZ-4845, AZ-4846, AZ-4847 | done (e77a0e8a) |

## Needs

none
