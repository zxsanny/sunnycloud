# Design decisions: az-3919-macos-platform-fs

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D1 | macOS puts a remotely deleted file into the Trash folder by renaming it there itself (`~/.Trash`, or `<volume>/.Trashes/<uid>`), not through Finder | reversible: yes (`src/desktop/daemon/src/platform_fs/unix/mac_trash.rs`); if wrong: nothing is lost, the file is moved or stays where it was (`TrashUnavailable`); standard: the same handle-relative move as the Linux trash, no privacy grant needed (measured 2026-12-13); cost: Finder's Put Back does not work for these files | revert the commit, or replace `mac_trash.rs` with a call to the system's trash function (that one takes a path, not a folder handle) | 2026-12-13 |

A second opinion from an independent agent (2026-12-13) reached the same mechanism.
