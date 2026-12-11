# Run with the real server: AZ-3668, AZ-3669, AZ-3670

**Date**: 2026-12-11 | **Result**: 12 of 12 scenarios pass (third run, on a fresh server)

The daemon's debug binary of this branch ran in a container on the client network of the server stack of `tests/compose.test.yml` (API, PostgreSQL, Caddy, identity provider), in a Docker project of its own. Each scenario drives the daemon over its socket and the server over its web API, and reads the database. The run was by hand: tests with the server stack are not kept (owner rule of 2026-12-02).

| Scenario | Acceptance criteria | Result | Seen |
|----------|---------------------|--------|------|
| Sign-in | AZ-3668 AC-1 to AC-3 | Pass | token in a 0600 file with one warning; denied and expired grants; no token in the log |
| First sync | AZ-3670 AC-4 | Pass | the same file keeps its node and revision; a conflict copy for the file that differs |
| Save in place | AZ-3669 AC-1 | Pass | an editor's save is one new revision of the same node; sent after 3.3 s |
| Rules | AZ-3669 AC-2 | Pass | excluded files never reach the server, also after new rules |
| Mass delete | AZ-3669 AC-3 | Pass | 250 local deletes held; nothing deleted on the server until confirmed |
| Offline and restart | AZ-3669 AC-4 | Pass | offline edits sent once; a 120 MB upload cut by a kill goes on, one revision |
| Remote changes | AZ-3670 AC-1, AC-2 | Pass | a new file is here after 0.11 s; delete to the trash, move, both sides of an edit kept |
| Hostile names | AZ-3670 AC-3 | Pass | names the server refuses stay here; none touches anything but its own file |
| Crash during apply | AZ-3670 AC-6 | Pass | a daemon killed during 23 downloads ends with every file and no leftover |
| Restored server | AZ-3670 AC-5 | Pass | after a restore with a new epoch every pair is compared; nothing deleted |
| Long absence | D25 | Pass | files deleted elsewhere while the daemon was away longer than tombstones live go to the trash |
| Sign-outs | AZ-3668 AC-4 | Pass | a session-only route answers 403; signed out 1.9 s after the device was revoked; logout with the server down deletes the token |

## Found and fixed

| # | Sev | Finding | Fix |
|---|-----|---------|-----|
| 1 | Medium | A home without `~/.local/share` sent remote deletes to the trash at the top of the disk; for a user on the system disk that trash cannot be written, and the deletes failed | The data home is made when it is missing, as the trash specification asks (`platform_fs/linux/trash.rs`) |
| 2 | Low | When the start at sign-in could not be read, the log had an ERROR "a call of the settings window or the tray failed" although no call failed | A warning that says it is shown as off (`control/mod.rs`) |

The first two runs failed through faults of the run itself: the database role of the application sees no rows outside a request, because of row security (now a gotcha), and the bandwidth limit is in KB/s.

## Not run

- Windows (AZ-3669 AC-5, the recycle bin, the names of Windows): the laptop was locked.
- The tray and the keyring: the client container has no session bus.
