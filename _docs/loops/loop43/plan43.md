# Autodev Loop Plan — Loop 43

loop: 43
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | AZ-4856 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the full suite on rig, under the power guard |
| test-spec-sync | 12 | Test-Spec Sync | no | no acceptance criterion of the product changes |
| update-docs | 13 | Update Docs | yes | client protocol, web app, acceptance runbook |
| security | 14 | Security Audit | no | no new route, input or right |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | no | nothing in the server changed |
| smoke | - | Smoke | yes | the built page in a real browser, light and dark |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation

| batch | tasks | status |
|-------|-------|--------|
| 1 | AZ-4856 | done |

## Needs

none
