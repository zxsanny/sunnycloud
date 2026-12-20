# Autodev Loop Plan — Loop 10

loop: 10
kind: product
confirmed: true
branch: dev
ship: false
origin: operator

Work: the Google Drive import epic AZ-4721, all five tasks (21 points). The operator named it the work of this session
(chat, 2026-12-19). This loop runs from a second main session in the Mac clone, beside zxstation's main session, both on
`dev` (operator, 2026-12-19: "in case of troubles it would be just a merge a bit more difficult"). The claim is pushed at
once so zxstation's next fetch sees the five specs taken and loop 10 used.

## Steps
| id | step | name | include | reason |
|----|------|------|---------|--------|
| decompose-feature | 9.5 | Decompose Feature | no | already decomposed: AZ-4722..AZ-4726 in `_dependencies_table.md` |
| implement | 10 | Implement | yes | AZ-4722, then AZ-4723, then AZ-4724 and AZ-4725, then AZ-4726 (dependency order) |
| feature-assess | 10.5 | Feature Assessment | yes | always after implement |
| run-tests | 11 | Run Tests | yes | always |
| test-spec-sync | 12 | Test-Spec Sync | yes | new acceptance checks in all five tasks |
| update-docs | 13 | Update Docs | yes | new routes under `/api/v1/imports/google-drive`, a background job per connected account, realtime frames, two secret files |
| security | 14 | Security Audit | yes | `full` pre-selected: OAuth tokens and a client secret, outbound calls to Google, untrusted names from Drive, a new background job, complexity 21 |
| performance | 15 | Performance Test | no | no latency or throughput acceptance check |
| local-deploy | — | Local deploy | yes | always (see Needs: the acceptance stack runs on zxstation only) |
| smoke | — | Smoke | yes | the routes without a client (`feature_off`), the web page, and a real connect plus a small import where Google's redirect allows it |
| deploy | 16 | Deploy | no | not a ship loop unless the operator asks for the rig deploy |
| release | 16.5 | Release | no | no deploy |
| migration | 16.7 | Cutover | no | new tables only, no cutover |
| retrospective | 17 | Retrospective | no | routine loop |

## Needs

| need | for | verified by | status |
|------|-----|-------------|--------|
| Google OAuth client, Drive API on, scope `drive.readonly` (N21) | smoke: a real connect and import | file names on rig (`_docs/04_deploy/google_drive_import_setup.md` step 7) | ok (closed 2026-12-19) |
| A stack the client may return to: the client's only redirect is `https://drive.zxsanny.com/api/v1/imports/google-drive/callback` | smoke: a real connect and import | the redirect list in the setup doc | open: a real connect works on rig only; decide at P3 (smoke on the local stack without Google, or a rig deploy) |
| The acceptance stack (`scripts/dev/acceptance-up.sh`) | local-deploy, smoke, browser specs | it starts processes with `systemd-run --user` | open: Linux only, runs on zxstation, not on this Mac |

## State pointer

`_docs/_autodev_state.md` is tracked and zxstation's main session writes its own pointer and its `## Worktrees` registry
there. This session keeps its loop 10 pointer in that file on disk only: it syncs with `git pull --rebase --autostash`,
resolves a conflict in that file by keeping zxstation's text plus this `## Current Step`, and restores the file to
`origin/dev`'s version before every commit, so its pointer is never pushed over zxstation's. The loop's history is this
plan and `record10.md`.
