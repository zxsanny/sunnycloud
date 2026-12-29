# Autodev Loop Plan — Loop 54

loop: 54
kind: product
confirmed: true
branch: dev
ship: false

Short loop (`worktree-isolation.md` §Short loop): one image digest in every place that names it, no product code, no new task spec.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one small task |
| implement | 10 | Implement | yes | `_docs/02_task_plans/postgres-18-7/queue_item.md` |
| feature-assess | 10.5 | Feature Assessment | no | short loop |
| run-tests | 11 | Run Tests | yes | an 18.6 folder opened by 18.7; the full Rust run against 18.7; pinning |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | yes | the release runbook: what the next deploy does to the database |
| security | 14 | Security Audit | yes | an image of the live system changes |
| performance | 15 | Performance Test | no | no latency target |
| local-deploy | - | Local deploy | yes | the test database on rig moves to 18.7 |
| smoke | - | Smoke | yes | data kept across the change; CI builds the data server image |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
