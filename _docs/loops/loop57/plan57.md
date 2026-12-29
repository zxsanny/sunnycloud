# Autodev Loop Plan — Loop 57

loop: 57
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): one lock in the desktop client and its test, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/desktop-start-waits-for-old-run/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | lint, the full Rust run, the feature legs, audit, pinning |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | no | no contract changes |
| security | 14 | Security Audit | no | no trigger: no dependency, access or data format changes |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the desktop client is built by the full run |
| smoke | - | Smoke | yes | the unsteady test is repeated |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
