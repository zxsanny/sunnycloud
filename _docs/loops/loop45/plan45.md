# Autodev Loop Plan — Loop 45

loop: 45
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | AZ-4928 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the crates that use TLS on rig under the power guard; the full suite in CI |
| test-spec-sync | 12 | Test-Spec Sync | no | no product acceptance criterion changes |
| update-docs | 13 | Update Docs | yes | sync_core and identity descriptions |
| security | 14 | Security Audit | yes | full: a dependency change in cryptography |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the real client built from this commit; no server screen or route changes |
| smoke | - | Smoke | yes | the real client against the live site |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

| need | for | verified by | status |
|------|-----|-------------|--------|
| The owner's Mac with Xcode | iPhone and macOS build | not reachable from rig | asked 2026-12-27 (N32) |
| The Windows laptop | Windows build of the desktop app | not reachable from rig | asked 2026-12-27 (N32) |
