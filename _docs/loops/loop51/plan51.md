# Autodev Loop Plan — Loop 51

loop: 51
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one task |
| implement | 10 | Implement | yes | rust-duplicate-libraries: remove the pairs our own manifests cause, list the rest |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the full Rust run, lint, audit and deny |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | yes | the item's result |
| security | 14 | Security Audit | no | `cargo audit` and `cargo deny` run in the checks; only a test tool changes its library |
| performance | 15 | Performance Test | no | no product code changes |
| local-deploy | - | Local deploy | yes | nothing to deploy: no product code changed |
| smoke | - | Smoke | yes | the trial left nothing behind |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |
