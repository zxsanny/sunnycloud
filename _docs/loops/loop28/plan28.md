# Autodev Loop Plan — Loop 28

loop: 28
kind: product
confirmed: true
branch: loop/28-office-process first (AZ-4771), then loop/28-excel-editor
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| new-task | 9 | New Task | no | written in loop 23 (AZ-4771 to AZ-4774) |
| implement | 10 | Implement | yes | AZ-4771 goes to `dev` on its own, the Word session waits for it; then AZ-4772 to AZ-4774 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | server and web |
| test-spec-sync | 12 | Test-Spec Sync | yes | Excel criteria |
| update-docs | 13 | Update Docs | yes | component 22, contracts `live_edit.md` and `office_process.md` |
| security | 14 | Security Audit | yes | `lite`, inside the independent review: uploaded files are parsed on the server |
| performance | 15 | Performance Test | no | AZ-4773 AC-4 is checked in the smoke walk |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | always |
| deploy | 16 | Deploy | no | not asked |
| release | 16.5 | Release | no | not asked |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs
None.
