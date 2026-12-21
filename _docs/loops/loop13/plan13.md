# Autodev Loop Plan — Loop 13

loop: 13
kind: product
confirmed: true
branch: dev
ship: false
origin: operator

Work: AZ-4733, one shared pool of space for the people of a server (5 points), from queue item `team-shared-pool`.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | 5 points |
| implement | 10 | Implement | yes | AZ-4733 |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | AC-39 and AC-74 reworded |
| update-docs | 13 | Update Docs | yes | quota contracts, component, configuration |
| security | 14 | Security Audit | yes | `lite` |
| performance | 15 | Performance Test | no | one `statvfs` per quota view |
| local-deploy | — | Local deploy | yes | always |
| smoke | — | Smoke | yes | the storage meter and an upload above the old limit |
| deploy | 16 | Deploy | no | not a ship loop |
| release | 16.5 | Release | no | |
| migration | 16.7 | Cutover | no | no schema change |
| retrospective | 17 | Retrospective | no | routine |

## Needs
On rig, `SUNNYCLOUD_DEFAULT_QUOTA=100GiB` in `shared/.env` must go before the pool takes effect there.

## Implementation
One batch: contracts (`SharedSpace`, optional default), 04 `BlobVolumeSpace`, 07a view and ledger, 03 pre-check and import room,
07 and 11 answers, 12 wiring, the web storage meter, account card and Quotas tab, deploy examples, docs.
