# Autodev Loop Plan — Loop 41

loop: 41
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | split into two tasks by hand (5 + 3 points) |
| implement | 10 | Implement | yes | AZ-4824, AZ-4825 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the full suite on rig, 24 threads |
| test-spec-sync | 12 | Test-Spec Sync | yes | a new project AC, NFT-RES-24 |
| update-docs | 13 | Update Docs | yes | ADR-008, data model, contracts, runbook |
| security | 14 | Security Audit | yes | authentication change |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | without the sandbox (N29) |
| smoke | - | Smoke | yes | mock provider that refuses a person |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation

| batch | tasks | status |
|-------|-------|--------|
| 1 | AZ-4824 | in progress |
| 2 | AZ-4825 | pending |

## Needs

| need | for | verified by | status |
|------|-----|-------------|--------|
| A Google Workspace test person who can be suspended and deleted (N30) | the real check against Google; not this loop's code | a sign-in, a suspension, then a refusal in the log | open |
