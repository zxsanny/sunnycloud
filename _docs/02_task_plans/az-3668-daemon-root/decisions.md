# AZ-3668 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| AZ-3668-1 | A damaged index is replaced by a new one by itself, and the old file is kept beside it | reversible: yes, the old file is there; if wrong: one full comparison with the server, which deletes nothing (AC-41) | a question in the window | 2026-12-11 |
| AZ-3668-2 | The device token is stored under one fixed name, not one per account | reversible: yes; one daemon has one account | `auth/credentials.rs` | 2026-12-11 |
| AZ-3668-3 | A second daemon of the same user ends with exit code 0 | reversible: yes; if wrong: a start script does not see that one was running already | `main.rs` | 2026-12-11 |
| AZ-3668-4 | A token store that cannot be read (locked keyring) is asked again every 60 s | reversible: yes, one constant; if wrong: sync starts up to a minute after the keyring is opened | the constant in `runtime/` | 2026-12-11 |
