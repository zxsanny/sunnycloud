# Autodev Loop Plan — Loop 58

loop: 58
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): one CI action, no product code, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/setup-java-6/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | pinning check; the `mobile` jobs in CI |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | no | no contract changes |
| security | 14 | Security Audit | yes | a CI action changes |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | no | nothing that is deployed changes |
| smoke | - | Smoke | yes | the phone app builds in CI |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
