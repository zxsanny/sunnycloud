# Step 1: zxstation as a second data server (draft, not yet decomposed)

2026-12-03. Parent: `requirements.md` (P1, P3, P4e, E1-E3, T4), `decisions.md` D1 (option A's mechanism), D3 (machines
dial out to the main server, no BitTorrent).

## Outcome

zxstation holds a verified copy of every stored file and an automatic copy of the database. The owner can see how far
behind it is, and a restore of the whole site from zxstation has been tried once.

## What it does

- zxstation connects to rig (rig cannot reach it) over HTTPS with its own machine credential, enrolled by the admin;
  never a user's sign-in.
- It copies files exactly as rig stores them (already encrypted), verifies each, and counts it only after that.
- A file rig loses or finds damaged is fetched back from zxstation and verified before use.
- Deletions reach zxstation only after the trash time has passed; a sudden mass deletion stops it and raises an alarm.
- The database is copied automatically, at least daily, encrypted before it leaves rig.
- The space it may use is set at install time (R3); when full it stops and says so, and drops no required copy.

## Draft acceptance checks

| id | check |
|----|-------|
| S1-1 | A new file on rig appears on zxstation, verified, within 15 minutes while both are up and the link is idle |
| S1-2 | With zxstation off for a day, rig works as before; afterwards zxstation catches up without re-copying files it has |
| S1-3 | A file damaged on rig is served correctly after being restored from zxstation; a file damaged on zxstation is detected and re-copied |
| S1-4 | Status shows, for the whole site, files and bytes still missing on zxstation and the age of the last database copy |
| S1-5 | A restore onto an empty machine from zxstation's files and database copy brings every file back with equal hashes |
| S1-6 | Nothing on zxstation can be read without the keys the owner chose to put there |
| S1-7 | An installation with no second data server behaves and installs as today (AC-22) |

## Open decision before tasks are written

**What can zxstation read?** Needs attention: keys.

| | A: sealed copy | B: standby that can take over |
|---|---|---|
| zxstation holds | encrypted files and database copies sealed to the owner's key (age, as in `.sops.yaml`) | also the master key and a readable database |
| If zxstation is broken into | encrypted data only | every file and account can be read |
| If rig dies | the owner brings the master key and their age key, then restores | zxstation can be switched to serve with no key from outside |
| Restore test | needs the owner's keys | can run unattended |

Recommendation: A, decided by "nothing leaks". Second opinion: the independent check for D1 proposed a copy "with no
master key" and a manual switch-over: agrees on no master key; it left sealing the database copy as an owner question.
**Flagged**: `revisit-security`.

## Not decided here

Disk on zxstation (need N7). Taking over by itself when rig dies (out: manual). Trash itself is step 2.
