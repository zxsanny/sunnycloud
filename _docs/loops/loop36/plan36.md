# Autodev Loop Plan — Loop 36

loop: 36
kind: product
confirmed: true
branch: dev
ship: false

Queue item: upload links, AZ-4787 to AZ-4789 (ADR-027). The owner decided D78 to D80 on 2026-12-24.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| implement | 10 | Implement | yes | three tasks |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | AC-101 |
| update-docs | 13 | Update Docs | yes | contracts, data model, web |
| security | 14 | Security Audit | yes | write access without an account |
| performance | 15 | Performance Test | no | the upload path is the existing one |
| local-deploy | — | Local deploy | yes | a test stack of its own |
| smoke | — | Smoke | yes | owner and visitor in a browser |
| deploy | 16 | Deploy | no | not asked for |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | runs with the next release; three new columns |
| retrospective | 17 | Retrospective | no | routine loop |

## Implementation
Three batches, in order: AZ-4787, AZ-4788, AZ-4789.
