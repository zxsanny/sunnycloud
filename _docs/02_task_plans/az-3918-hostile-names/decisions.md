# AZ-3918 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D29 | A synced file or folder that the user renames to a name the server does not accept (control or bidi characters, over 255 bytes) stays on the server under its old name. Until now the old path looked deleted, and the server's copy went to its trash while the file was still on this computer | reversible: yes, one check before deletes are sent (`src/desktop/daemon/src/pair_worker/deletes.rs`, `has_refused_name_now`); if wrong: nothing, the server keeps a copy too long, until the next rescan after the file gets a good name or is deleted; standard: the file id, which already tells a move from a delete (`pair_worker/moves.rs`, `follow_file`); no critical resource. Found by the independent check for D30. Limits: a program that saves the file under the bad name as a new file (another id), or a file moved into a folder with such a name, still counts as deleted and goes to the server's trash | remove the check | 2026-12-10 |

## Asked

### D30: Where the settings window reads the files that cannot be synced

**Needs attention because**: it extends the interface between the daemon and the settings window (`ipc_schema`), a shared contract that several components implement, and the contract leaves the point to the owner.
**Came up in**: AZ-3918 AC-5 (FT-N-51); the same gap is flagged in AZ-3917 and AZ-3900.
**Decision**: some files cannot be synced until the user does something: a name the server refuses, a full quota, a file that is too large. The daemon knows them (`FrontStatus.rejected`, `Entry.problem`), and the approved screen design has an "Errors" list for them. The interface has no field and no method that carries them.

**Evidence**: open point 2 of `_docs/02_document/contracts/14_desktop_daemon/ipc_schema.md:129`; "Skipped" and "Errors" are two lists in `_docs/02_document/ui_mockups/desktop-settings.html:260-283`; FT-N-51 `_docs/02_document/tests/blackbox-tests.md:2997`; AZ-3917 (daemon side) and AZ-3900 (screens, "Errors" excluded for now). Code that changes: `src/desktop/ipc_schema/src/{types,methods,control,lib}.rs`, `src/desktop/settings/src/daemon_client/typed.rs`, `src/desktop/settings/test-tools/src/{state,script}.rs`, the fakes and samples of their tests. Nothing of it is released yet.
**Not verified**: the macOS tasks AZ-3919 and AZ-3920, and the UI suite AZ-3911.

| | A: a list of its own | B: more reasons in "Skipped" |
|---|---|---|
| What it is | Method `list_problems` (paged, like `list_skipped`), `ProblemEntry {pair_id, rel_path, reason}`, counter `problem_count` in `DaemonStatus`. An unknown reason reads as "could not be synced" | New `SkipReason` values, sent by `list_skipped` |
| Reversible | yes: new reasons and fields only add | costly after the release: an older window cannot read a page with a reason it does not know |
| If it is wrong | nothing: lines in a list on this computer | nothing |
| Standard | the pattern of `list_skipped` and `list_escaped` | an existing method, with another meaning |
| Critical resource | none named | none named |
| Automation | by itself | by itself |

**Simplest alternative**: B. It loses because "left alone on purpose" and "you have to do something" end up in one list with one counter, so neither the window nor the tray can say that something is wrong.

**What goes wrong → what happens**

| who or what is wrong, and in which direction | A | B |
|-----------------------------------------------|---|---|
| The window is older than the daemon for a moment | It does not show the list; everything else works | The whole "Skipped" page cannot be read |
| A name with bidi characters in the list | The window has to show such characters in a visible form (AZ-3900), or the line reads differently from the real name | The same |
| A full quota over thousands of files | The counter changes often: several changes have to become one event (AZ-3917) | The same |
| Pages with long names | A page is limited by its size too, not only by its count (AZ-3917) | The same |

**Recommendation**: A, decided by what is cheap to change later and by the approved screen design.
**Second opinion**: a paged `list_problems` with a counter, fed by the rejected names and the stored refusals: agrees. The session had no written option before it read the reply.
**Outcome**: asked 2026-12-10, waiting: OPERATOR_TODO D30
**Flagged**: no
