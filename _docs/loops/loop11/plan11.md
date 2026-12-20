# Autodev Loop Plan — Loop 11

loop: 11
kind: product
confirmed: true
branch: dev
ship: false
origin: agent

Work: AZ-4729, Android makes no picture of the Vault tab (2 points), from queue item
`android-vault-screens-no-pictures`. Main session on zxstation; the Mac clone's main session runs loop 10 on `dev` beside it.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 2 points |
| implement | 10 | Implement | yes | AZ-4729 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | no | unit-level ACs only; no blackbox scenario changes (owner 2026-12-02) |
| update-docs | 13 | Update Docs | yes | `vault_channel.md` gets a command (1.1.0) |
| security | 14 | Security Audit | yes | `lite`: screen protection of decrypted names |
| performance | 15 | Performance Test | no | no perf AC |
| local-deploy | — | Local deploy | yes | always: build the vault APK |
| smoke | — | Smoke | yes | the APK on the virtual phone: screenshot of the Vault tab refused, of Backup allowed |
| deploy | 16 | Deploy | no | not a ship loop |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | none |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs
| need | for | verified by | status |
|------|-----|-------------|--------|
| Android SDK and an emulator image on zxstation | local-deploy, smoke | `sdkmanager`/`emulator -list-avds` | to verify at P3 |
