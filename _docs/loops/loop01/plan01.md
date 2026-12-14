# Autodev Loop Plan — Loop 1

loop: 1
kind: product
confirmed: true
branch: loop/1-text-editor
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| new-task | 9 | New Task | no | not_in_plan: the spec is in `todo/` |
| decompose-feature | 9.5 | Decompose | no | 3 points |
| implement | 10 | Implement | yes | AZ-4635 |
| feature-assess | 10.5 | Feature assess | yes | |
| run-tests | 11 | Run tests | yes | web suite |
| test-spec-sync | 12 | Test-spec sync | yes | new AC-83 |
| update-docs | 13 | Update docs | yes | web app module docs |
| security | 14 | Security | yes | `lite`: file content shown and written back |
| performance | 15 | Performance | no | no performance requirement |
| local-deploy | — | Local deploy | yes | |
| smoke | — | Smoke | yes | |
| deploy | 16 | Deploy | no | not a ship loop |
| release | 16.5 | Release | no | not a ship loop |
| migration | 16.7 | Migration | no | no data change |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

none
