# AZ-3895 to AZ-3900 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| AZ-3895-1 | The second question before a mass delete is drawn in the window on every system, not as a system message box | reversible: yes; if wrong: the question looks less like the system; standard: DESIGN.md asks for questions in place, and on Linux the system's box can fail unseen (AZ-3884) | a message box on Windows in `app/` | 2026-12-11 |
| AZ-3895-2 | The question is withdrawn when the numbers of the hold change | reversible: yes; if wrong: the user is asked once more | one filter in `model/attention.rs` | 2026-12-11 |
| AZ-3895-3 | The buttons of a hold name the side: "Keep and upload again" / "Delete here too" when the files were deleted on the server | reversible: yes, texts only; the calls are the same two | `hold_text` | 2026-12-11 |
| AZ-3895-4 | "Remove" of a pair asks no question | reversible: yes; if wrong: the pair has to be added again; no file is deleted (AZ-3917-3) | a question in `model/folders.rs` | 2026-12-11 |
| AZ-3895-5 | The computer's name is sent as the device name at sign-in | reversible: yes; if wrong: the list of devices on the web shows a name the user did not choose | `device_name` in `app/worker.rs` | 2026-12-11 |
| AZ-3895-6 | The Account tab is in front when nobody is signed in, else Folders | reversible: yes; nothing else works before the sign-in | one line in `app/view.rs` | 2026-12-11 |
| AZ-3895-7 | `src/deny.toml`: GPL-3.0-only for the Slint crates by name, BSL-1.0 and BSD-2-Clause for three small crates, and three "unmaintained" notices until 2027-03-11 | reversible: yes; the GPL route is ADR 012, the two others are compatible with it; no notice is a vulnerability | remove the entries | 2026-12-11 |
