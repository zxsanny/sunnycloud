# Team spaces with one shared pool (proposal)

2026-12-21. Status: proposed; copies on members' computers: always two (D66, owner 2026-12-21). Market: `market.md`. Decisions: `decisions.md`.

**2026-12-22**: the owner: "wait, family members just see and use my data". Section 3 and steps 4 and 5 are parked: members do not lend storage.

**Taken up again 2026-12-22**, after an example of what it means. The owner: "aha, that's a nice feature. And all disks would be available under the 1 team? implement it". All disks form one team space. Section 3 and steps 4 and 5 are in work.

**The owner's words**: "all of them is mine, and I can register people as my family and they would have full access to
that"; "I think team spaces it is. I think each team member could add their storage as well"; "System should check all the
team's connected devices free real space, and quota should be team shared, I think for now. Maybe we can have multiple
sharing models".

## In short

The people of a server are one team with one pool of space, as in a Google or Dropbox family plan. The pool is not a number
somebody types: it is measured from the disks that are connected. Files are private, shared with a person, or in a team
folder that belongs to nobody. Later, members' computers that stay on can lend disk space without being able to read it.

## 1. The shared pool

- A person without an own limit draws from the pool, for private files and team folders alike. A person with an own limit
  (`quota.limit_bytes` set) is held to it as well: a cap for a child or a guest. People who signed themselves up keep
  their fixed limit (5 GiB today, `src/components/07a_quota/src/admin.rs` `initialize_signed_up`).
- Step 1 (main server only): free in the pool = free bytes of the file disk - the free-space floor - bytes promised to
  running uploads. Trash, previews and other programs' files are counted because the disk is measured, not added up.
- The page shows "You use 63 MB. The team has 1.3 TB free", and to the admin who uses how much.
- When space runs low everybody sees it before uploads are refused. Nothing is ever deleted to make room.

## 2. Sharing models

| Model | Belongs to | State |
|---|---|---|
| Private | one person | exists |
| Shared with a person, view or edit | the person who shares | exists (ADR-020) |
| Shared vault | the owner of the vault | exists (ADR-021) |
| Public link to a file | the owner of the file | exists |
| **Team folder** | the team; stays when a member leaves | step 2: an account nobody signs in to, whose top folder is shared through `node_shares` (ADR-020, D56 A) |

A new member can be put into the family's team folder at the invite, so "register them and they have access" is one step.

## 3. Members lend storage

A new machine role, the **storage machine**, beside the data server of ADR-019:

| | Data server (exists) | Storage machine (new) |
|---|---|---|
| Whose | the owner's own | any member's |
| Keeps | everything, and the database | encrypted copies the main server sends it |
| Can read files | yes: it holds the master key | no: no key, no names, no database; it sees ids, sizes and times |
| Can take over the site | yes | no |

**A member's computer must never be an ordinary data server**: it would hold the key to every person's files.

- It connects out to the main server, so a home router needs no change. It joins with a code, as a data server does.
- It reports real free space; its owner sets the most it may lend and how much must stay free.
- **Copies**: a file leaves the main server's disk only after two storage machines, of different members when possible, hold
  a proven copy (D66).
- **What counts**: a machine reachable at least 90 % of the last 7 days (starting value). A sleeping laptop adds nothing.
  Phones never lend space.
- **Size of the pool**, with M the room on the main server and L1..Ln the room of the machines that count:
  `M + min(sum(L) / 2, sum(L) - largest L)`

| Main server | Lent | Pool |
|---|---|---|
| 1.4 TB | nothing | 1.4 TB |
| 1.4 TB | 1.8 TB | 1.4 TB (one machine cannot hold two copies; it gives second copies, not space) |
| 1.4 TB | 1 TB + 1 TB | 2.4 TB |
| 1.4 TB | 1.8 TB + 1 TB | 2.4 TB |

A file still on the main server has one certain copy, as today; spare room on the machines is used for second copies.

**What goes wrong → what happens**

| Fault | Result |
|---|---|
| One machine is off | the other copy is used |
| Both holders are off | the file shows as unavailable for now, never as damaged (AC-73) |
| A machine is gone for good | its room stops counting, copies are made again; the limit falls, uploads may stop, nothing is deleted |
| Its owner fills the disk | the pool shrinks at the next report |
| A dishonest machine | it has only encrypted bytes; changed bytes fail the check; random checks catch missing ones |
| The main server drops its copy too early | data loss: the worst fault. It drops only after both machines confirm the digest and pass a read-back |
| The main server is lost | storage machines are useless without its database and key; the data server (zxstation) stays necessary |
| An account is deleted | its keys are destroyed within 15 min; bytes on a machine that is off go when it reconnects (AC-27 needs this wording) |

**Missing in the code today**: a machine without the key cannot check a copy (`src/components/04_blobstore/src/stored/check.rs:1`
opens the data key; `blobs` has no digest of the stored bytes); a data server reports used bytes and its limit, not free bytes
(`src/components/21_data_server/src/status/mod.rs:109`); "not on the main disk" means damaged
(`src/components/04_blobstore/src/reader/finding.rs:29`), and every reader must learn "held elsewhere".

## 4. Order

1. **Shared pool** on the main server's real free space.
2. **Team folders** on in-place sharing; the 27 specs AZ-4474..4500 are replaced.
3. **zxstation as data server** (built; waits for needs N7, N8) and free bytes in its status: a second copy of everything.
4. **Storage machines, Linux first**, holding second copies only: digest, random checks, reports. Safety, no space yet.
5. **Files move out** to two storage machines and the pool grows. Windows and macOS follow.

Steps 1 and 2 need nobody's hardware. Step 5 is worth starting when the main disk fills: 1.4 TB is free, and the owner's Google
Drive import needs 0.4 TB.

## 5. Open for the later steps

- With an enrolled data server that keeps everything, a pool larger than its disk ends that promise (step 5).
- Not verified: effort of steps 4 and 5, video playback from a member's home line, Cloudflare's terms for such traffic,
  whether the desktop app can host the role on Windows and macOS (it runs at login only, `restrictions.md`).
