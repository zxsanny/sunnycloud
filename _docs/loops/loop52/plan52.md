# Autodev Loop Plan — Loop 52

loop: 52
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | one task |
| implement | 10 | Implement | yes | revision-delete-missing-index: two indexes, measured before and after |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | migrations up, down and up; the full Rust run with coverage, lint, feature legs |
| test-spec-sync | 12 | Test-Spec Sync | no | no product criterion changes |
| update-docs | 13 | Update Docs | yes | data_model.md, the item's result |
| security | 14 | Security Audit | no | no new input, right or dependency |
| performance | 15 | Performance Test | yes | the item's own measurements |
| local-deploy | - | Local deploy | yes | the migrations run on a scratch database |
| smoke | - | Smoke | yes | deletes timed with the shipped migrations |
| deploy | 16 | Deploy | no | no ship intent |
| retrospective | 17 | Retrospective | no | routine loop |
