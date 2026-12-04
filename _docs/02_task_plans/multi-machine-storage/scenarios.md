# Step 1 usage scenarios

2026-12-03. Tasks are tickets AZ-4509 to AZ-4525 (`_docs/02_tasks/todo/` for the copy slice, `backlog/` for takeover). "proposed": the owner has not walked or confirmed the row; the decision it rests on, if any, is named.

| id | scenario | what happens | task, AC | rests on | status |
|----|----------|--------------|----------|----------|--------|
| SC-1 | First use: the admin sets up zxstation | the install asks for disk and space and runs under its own account; the machine is enrolled and starts the full copy | AZ-4517 AC-1 | R3, R4, P1 | proposed |
| SC-2 | Everyday: a file is added on rig | a verified copy is on zxstation within 15 minutes | AZ-4521 AC-1 | S1-1 | proposed |
| SC-3 | zxstation is off for a day | rig works as before; later only the missing files are transferred | AZ-4513 AC-1 | S1-2 | proposed |
| SC-4 | Partial failure: the link drops or bytes arrive wrong | the file does not count and is tried again | AZ-4513 AC-2 | S1-2 | proposed |
| SC-5 | Full disk on zxstation | copying stops and says so; nothing held is dropped | AZ-4513 AC-4 | R3 | proposed |
| SC-6 | A file is damaged on rig or on zxstation | it is restored from the other side after verification | AZ-4515 AC-1 | S1-3 | proposed |
| SC-7 | Very many files disappear at once on rig | zxstation removes nothing, raises an alarm and waits for the admin | AZ-4514 AC-3 | step text | proposed |
| SC-8 | The database copy falls behind or the link is down | an alarm after a minute; rig is not harmed | AZ-4518 AC-2 | S1-9, D7 | proposed |
| SC-9 | Takeover: rig is lost | the admin sees what is missing, confirms, and zxstation serves under the same address | AZ-4522 AC-1 | D6, S1-5 | proposed |
| SC-10 | The old main server returns | it refuses every change and removes nothing | AZ-4523 AC-1 | S1-8 | proposed |
| SC-11 | Going back to rig | rig is brought up to date, its own unsent changes are listed, the admin switches back | AZ-4524 AC-4 | step text | proposed |
| SC-12 | An installation with one machine | it installs, upgrades and behaves as today | AZ-4521 AC-2 | S1-7, AC-22 | proposed |

## Checks and requirements, one owner each

| check or requirement | state | owner task |
|----------------------|-------|-----------|
| S1-1 | draft check | AZ-4521 |
| S1-2 | draft check | AZ-4513 |
| S1-3 | draft check | AZ-4515 |
| S1-4 | draft check | AZ-4520 |
| S1-5 | draft check | AZ-4522 |
| S1-6 | draft check | AZ-4517 |
| S1-7 | draft check | AZ-4521 |
| S1-8 | draft check | AZ-4523 |
| S1-9 | draft check | AZ-4518 |
| P1 data servers marked by the admin | owner | AZ-4511 |
| E1 stored files stay encrypted on a data server | owner | AZ-4512 |
| E2 zxstation holds the key and what it needs to serve | owner (D6) | AZ-4517 |
| D3 the data server dials out, own protocol | owner | AZ-4516 |
| D6 able to take over | owner | AZ-4522 |
| D7 loss of only seconds | owner | AZ-4518 |
| R3 disk and space asked at install (Linux terminal) | owner | AZ-4517 |
| R4 zxstation's 1.8 TB disk | owner (erase needs a further word) | AZ-4517 |
| E3 database copy travels encrypted, readable by the data server only | proposed | AZ-4518 |
| T4 removed items kept at least as long as on the main server | proposed | AZ-4514 |
| P4e a tested restore of the whole site | proposed | AZ-4525 |
| P3 per folder "1 of 2" | proposed | none: step 1 shows the whole site (AZ-4520) |

Not in step 1: the 30-day trash (T1 to T3), removal of originals from phones (P4 to P4d), the gallery, client apps, Windows and macOS installers, choosing folders per machine (P2), a pool that adds space.
