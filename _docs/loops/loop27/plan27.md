# Autodev Loop Plan — Loop 27

loop: 27
kind: product
confirmed: true
branch: loop/27-files-context-menu
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 5 points, one task |
| implement | 10 | Implement | yes | AZ-4762 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the web steps; no Rust source changes |
| test-spec-sync | 12 | Test-Spec Sync | no | no system AC or NFR changes |
| update-docs | 13 | Update Docs | yes | transfer_service contract, 16 web_app description |
| security | 14 | Security Audit | yes | `lite` |
| performance | 15 | Performance Test | no | no latency or load criterion |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | always |
| deploy | 16 | Deploy | no | not asked |
| release | 16.5 | Release | no | not asked |
| migration | 16.7 | Cutover | no | no data change |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs
none
