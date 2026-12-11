# AZ-3669 and AZ-3670 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| AZ-3669-1 | A hold ends only after its deletes were passed on or taken back; until then the pair stays held | reversible: yes; if wrong: a crash in between asks the user again, nothing is deleted | `control/mod.rs`, `resolve_hold` | 2026-12-11 |
| AZ-3669-2 | `resolve_hold` with `RestoreFromServer` answers after the index knows what comes back, not before | reversible: yes; if wrong: the button waits a moment longer with many files | the same place | 2026-12-11 |
| AZ-3669-3 | The check that every flow operation has a production caller is a search written into the batch report, not a test | owner rule of 2026-12-02: no tests of the wiring | a test that reads the sources | 2026-12-11 |
| AZ-3670-1 | A missing data home (`~/.local/share`) is made with mode 0700 before the trash is used | the trash specification asks for it; if wrong: an empty folder in the user's home | `platform_fs/linux/trash.rs` | 2026-12-11 |
| AZ-3670-2 | A start at sign-in that cannot be read is a warning and shows as off, not an error of a call | nothing changes for the window | `control/mod.rs`, `autostart` | 2026-12-11 |
