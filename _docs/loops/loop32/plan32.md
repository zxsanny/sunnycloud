# Autodev Loop Plan — Loop 32

loop: 32
kind: product
confirmed: true
branch: dev
ship: false

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | split into its two parts at intake |
| implement | 10 | Implement | yes | AZ-4783, AZ-4784 |
| feature-assess | 10.5 | Feature Assessment | yes | always |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | new scenarios on the phone |
| update-docs | 13 | Update Docs | yes | phone_vault, vault_channel, sync_api, ADR-024 |
| security | 14 | Security Audit | yes | full: what a device remembers of a vault |
| performance | 15 | Performance Test | no | no performance requirement |
| local-deploy | — | Local deploy | yes | the v1.2 app is built |
| smoke | — | Smoke | yes | the app on a virtual phone |
| deploy | 16 | Deploy | no | not asked for |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | no table changes |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| Android SDK, JDK 21, emulator image | app build, smoke | folders in `~/Android/sdk` | ok |
| Docker from this session | smoke on the test stack | an image builds, a container's service runs under its own user | ok: the per-user engine, repaired on 2026-12-23 (N24, `_docs/gotchas/rootless-docker-under-develop-hides-resolv-conf.md`) |
