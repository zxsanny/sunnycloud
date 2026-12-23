# Autodev Loop Plan — Loop 26

loop: 26
kind: product
confirmed: true
branch: loop/26-vault-like-folder
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 3 points |
| implement | 10 | Implement | yes | AZ-4761 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the web job's steps; no Rust changes |
| test-spec-sync | 12 | Test-Spec Sync | no | no new product requirement |
| update-docs | 13 | Update Docs | yes | component 16, vault pages |
| security | 14 | Security Audit | yes | lite |
| performance | 15 | Performance Test | no | no performance requirement |
| local-deploy | — | Local deploy | yes | the built app with the fake API of the browser specs |
| smoke | — | Smoke | yes | always |
| deploy | 16 | Deploy | no | no ship intent |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | no data change |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs
none
