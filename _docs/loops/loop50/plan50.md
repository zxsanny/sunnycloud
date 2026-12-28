# Autodev Loop Plan — Loop 50

loop: 50
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one task |
| implement | 10 | Implement | yes | rust-linker-and-cranelift-trial: measure `mold` and Cranelift, adopt or refuse; and the owner's decision D89 of the same day: 13 long tests short every day, full size every night |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | the full Rust run, the 13 tests in both sizes, lint |
| test-spec-sync | 12 | Test-Spec Sync | yes | both sizes in the component test plans |
| update-docs | 13 | Update Docs | yes | the item's result, `environment_strategy.md`, the test time analysis, the CI documents |
| security | 14 | Security Audit | no | only tests, test order and a CI job change |
| performance | 15 | Performance Test | no | no product code changes |
| local-deploy | - | Local deploy | yes | nothing to deploy: no product code changed |
| smoke | - | Smoke | yes | the trial left nothing behind |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |
