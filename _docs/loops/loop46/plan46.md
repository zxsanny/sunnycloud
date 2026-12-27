# Autodev Loop Plan — Loop 46

loop: 46
kind: product
confirmed: true
branch: loop/46-zip-dragdrop-mts
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | four tasks named by the owner's own message |
| implement | 10 | Implement | yes | AZ-4931, AZ-4932, AZ-4933, AZ-4934 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | web suite and the changed crates here; the container suite in CI |
| test-spec-sync | 12 | Test-Spec Sync | no | no product acceptance criterion changes |
| update-docs | 13 | Update Docs | yes | contracts and descriptions of 03, 08, 10, 16 |
| security | 14 | Security Audit | yes | full: untrusted archives, encryption, a new dependency, more decoders |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the web app and the server built from this branch |
| smoke | - | Smoke | yes | in a real browser |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation
| batch | tasks | status |
|-------|-------|--------|
| 1 | AZ-4931 | done |
| 2 | AZ-4932 | done |
| 3 | AZ-4933, AZ-4934 | in progress |
