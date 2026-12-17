# Design decisions: sharing with users

## Asked

### D1: how a person reaches an item in another account's tree

**Needs attention because**: it is authorization, it adds routes and a stored format that clients will depend on, and it reverses D1 of `_docs/02_task_plans/team-folders/decisions.md` (separate spaces, answered 2026-12-03).
**Came up in**: chat, 2026-12-16: "is it possible to make it simpler? just share to emails", "or share to user ids", "and sharing table", "Also edit", "can this sharing be extended to the team spaces?".
**Decision**: every service, the row-level security and the upload sessions assume that the person who acts owns the tree. With editing that no longer holds.

**Evidence**: `src/components/11_http_api/src/registry/request.rs:81` (a handler's account is the caller's); `src/components/02_tree/src/publish.rs:109` and `:115` (active check and account lock on one account); `src/components/02_tree/src/service.rs:69`, `:128`, `:204` (the same for folder create, change and delete; only a move takes the lock, `:146`); `src/migrations/20261106140000_create_transfer_tables.up.sql:28` (`client_key` unique per account) and `:46` (commit id per account); `src/components/03_transfer/src/caps.rs:42` (limits per account); `src/components/11_http_api/src/realtime/session.rs:194` (pushes go to the owner only).
Added by the second opinion and checked: `src/components/03_transfer/src/commit.rs:171` (a save follows `base_revision` to its file, whatever the folder); `src/components/02_tree/src/revision_repo.rs:21` (`get_revision` checks the account only); `src/components/02_tree/src/conflict.rs` `revive` (a save revives every deleted folder above the file); `src/components/01_identity/src/account_repo.rs:69` (an account is deleted at the end, so rows naming it as member must go first); `_docs/02_document/contracts/11_http_api/api_v1_surface.md:225` (existing routes take the account from the caller only); acceptance checks AC-12, AC-21, AC-27, AC-57, AC-59, AC-74, AC-83.
**Not verified**: the web upload and editor code in detail, the quota recompute and doctor code, whether a running download is cut when a share ends, the cost of the walk up the folders under load.

| | A: shares table, check in 02 | B: team spaces (ADR-018, accepted 2026-12-03) |
|---|---|---|
| Reversible | yes to remove (drop the table, additive routes); `created_by` stays | costly: a change of model needs a data migration and new clients |
| If it is wrong | leak or data loss: one known member reaches one owner's files outside the share (not vaults) | leak: a non-member reads one space; personal files are out of reach |
| Standard | per-item grants are common practice (not researched); the check extends existing code; the live updates of one folder are our own | the account, feed and erase mechanisms reused; an account row as space is our own |
| Critical resource | none named | none named |
| Automation | by itself; manual: the owner reviews shares after a restore | by itself; manual: an admin creates spaces and members, the operator reviews memberships after a restore |

**Simplest alternative**: a check at the door only (06 and 11), then today's services with the owner's account. Lost: one unchecked id (`base_revision`, an upload id) opens the owner's whole account.

**What goes wrong -> what happens**

| who or what is wrong | A | B |
|---|---|---|
| a code bug skips the check | a member reaches the owner's private files | a non-member reaches one space |
| a careless or hostile editor | the owner's files are overwritten or deleted, also on the owner's desktop | the space's files are |
| a share ends while a write runs | the write commits first or is refused | the same |
| the owner's account is deleted | everyone loses the content | the space stays |
| restore from an older backup | ended shares come back, newer ones are gone | the same for memberships |
| a lost wake-up | the open page is late until the recheck | the same |

**Recommendation**: A, decided by the owner's request (share in place, by user id) and the simpler design; the check inside 02 is what makes it safe enough.
**Second opinion**: the same table, the same `received-shares` addresses, owner pays, check inside 02: agrees. It made the place of the check, the `base_revision` and revive rules and "a member can leave" explicit; all are taken into `design.md`.
**Outcome**: asked 2026-12-16, answer: "Build sharing table" (A). Recorded in ADR-020.
**Flagged**: `revisit-security`: the check in 02 is the only barrier between a member and the owner's other files (`design.md` section 3).

### D2: how the owner names the person

**Needs attention because**: it decides who can see that an account exists.
**Decision**: shares store a user id. Nothing today lets a user who is not an admin see other users.

**Evidence**: `_docs/02_document/contracts/11_http_api/api_v1_surface.md:170` (the user list is for admins); `src/components/01_identity/src/provider/mod.rs:120` (emails are read only with an allowlist); `src/migrations/20261105110000_create_identity_tables.up.sql` (`display_name` is always set, not unique).

| | A: pick from a list of names | B: enter the person's user id |
|---|---|---|
| Reversible | yes | yes |
| If it is wrong | leak: every signed-in user learns the names of the others | nothing |
| Standard | common in shared drives (not researched) | own invention in this form |
| Automation | by itself | manual: the person sends their id first |

**Recommendation**: A, decided by automation; accounts exist only by invite, so the list is people the admin let in.
**Second opinion**: B ("the grantee passes on their user id"): differs: nobody sees anyone's name, and the person must send an id first.
**Outcome**: asked 2026-12-16, answer: "From a list of names" (A).

### D3: how an open shared folder gets live updates

**Needs attention because**: it decides what a member learns about the owner's account, and it adds frames that web clients will depend on.
**Came up in**: AZ-4674, before batch 237.
**Decision**: the socket reads the change feed of the caller's own account. A member's page gets nothing, and the owner's feed names every changed item of the owner, also the private ones.

**Evidence**: `src/components/11_http_api/src/realtime/session.rs:213` (the feed of the caller's account); `src/contracts/src/feed.rs:108` (a change has the new parent only, and no vault mark); `_docs/02_document/contracts/11_http_api/realtime.md:85`, `:92` (numbers kept free for shares); `_docs/02_task_plans/user-sharing/design.md:54` (that folder only, over the existing socket); acceptance checks AC-86, AC-89.
**Not verified**: the cost per change (not measured), behaviour under the machine's full load.

| | A: the server remembers the open folder and pushes the difference | B: the server lists the folder again after each change and compares |
|---|---|---|
| Reversible | yes: new frame numbers, no stored data | yes, the same frames |
| If it is wrong | leak: a member sees names and sizes of the owner's private files | the same |
| Standard | snapshot and difference are common; the list per open folder is our own | the existing listing, read again |
| Critical resource | none named; a few short reads per change, about 100 bytes of memory per listed item | none named; the whole folder read for every change anywhere in the owner's account |
| Automation | by itself | by itself |

**Simplest alternative**: B. Lost: a folder with 10,000 items is read in ten parts for every change, and a rename between two parts looks like a removal.

**What goes wrong -> what happens**

| who or what is wrong | A | B |
|---|---|---|
| a lost wake-up | late by up to 2 s, then the recheck finds it | the same |
| the share ends | the page is told within about 2 s (limit 5 s) | the same |
| a code bug in the comparison | a private name is pushed | less likely: only the listing is compared |
| an editor fills the folder with files | a cap on the remembered items; above it the page has no live updates | longer reads |
| a slow client | the socket is closed after 10 s and opened again | the same |

**Recommendation**: A, decided by the cost per change; the comparison stays in 02, next to the check of the share, and returns only items of the open folder or items it had returned before.
**Second opinion**: A, with the same mechanism: agrees. It added the frame for the end with its reason, the cap, previews in a frame of their own, and the 2 s recheck.
**Outcome**: asked 2026-12-17, answer: "Remember the open folder" (A).
**Flagged**: `revisit-security`: the comparison in 02 decides which of the owner's items a member hears about.

### D4: what a save does after a conflict on a file shared on its own

**Needs attention because**: it changes what a save through a share goes to, and the contract is silent about the case.
**Came up in**: the independent read of batches 234 to 236 (finding 3 of `batch_236_loop1_review.md`).
**Decision**: the owner saves over an older version, so the member's version moves to a copy beside the file. The copy is outside the share. The member's next save names that version and is refused with "parent not found". The text stays in the member's browser only.

**Evidence**: `src/components/02_tree/src/conflict.rs:133` (the older content moves to a copy); `src/components/02_tree/src/shared.rs:314` (`file_to_save` finds the copy and refuses it); `src/components/03_transfer/src/shortcut.rs:26` and `src/components/03_transfer/src/commit.rs:223` (both fall back to a folder the member cannot reach); `src/components/02_tree/src/publish.rs:230` (the answer names the id of the copy, which is outside the share); `_docs/02_task_plans/user-sharing/design.md:50` and `_docs/02_document/contracts/06_sharing/user_shares.md:66`, `:74`; acceptance check AC-8 (a late save still becomes current, the other version is kept).
**Not verified**: how the owner's desktop app shows several copies.

| | A: save into the shared file, the other version becomes a copy at the owner | B: refuse with a clear answer, the member reloads and merges |
|---|---|---|
| Reversible | yes, no stored data; no client uses it yet | yes |
| If it is wrong | wrong content in that one file, the other version is in the copy | the member's text is lost when the page is closed |
| Standard | the rule for every other late save (AC-8) | own answer code; commits never answer that today |
| Critical resource | none named | none named |
| Automation | by itself | manual: the member merges by hand |

**Simplest alternative**: B. Lost: the text exists only in the open page, and a member who copies it over the new version replaces that version without a copy.

**What goes wrong -> what happens**

| who or what is wrong | A | B |
|---|---|---|
| two people save at once | the later one is current, the earlier one is kept | the same, then one of them is refused |
| a hostile editor | many copies in the owner's folder; possible today as well | the same |
| an unknown or foreign version number | the save goes to the shared file | refused |

**Recommendation**: A, because it loses nothing and is the rule everywhere else. The answer to the member no longer names the copy.
**Second opinion**: A, with the same mechanism: agrees. It added that the answer names the id of the copy today.
**Outcome**: asked 2026-12-17, answer: "Save it, keep a copy" (A).

### D5: An editor must not be able to delay the end of a share

**Needs attention because**: it decides when a person loses access to somebody's files, and a mistake lets a write through after the end.
**Came up in**: the independent security read of batches 237-239, finding 1 (High, Security).
**Decision**: the owner's end of a share waits in the same queue as the member's writes. An editor decides how many writes wait there and how long one takes. A commit of 500 new files with one name takes 84 s (measured 2026-12-17, optimised build: 200 files 8 s, 400 files 41 s), because every file searches its free name from number 1. The owner's call gives up after 30 s (`db_statement_timeout`), the share stays, and the editor can send the same commit again.

**Evidence**: the wait `06_sharing/src/members.rs` (`grant`, `end`, `hold_for_write`), the row lock `06_sharing/src/member_repo.rs` (`HOLD`), the name search `02_tree/src/conflict.rs` (`CopyNamer::next`) and `shared/names/src/conflict.rs`, the limit `shared/config/src/table.rs` (`db_statement_timeout`, `batch_max_entries`). The rule that must hold: `contracts/06_sharing/user_shares.md`, Invariants ("A write commits before `end` returns, or is refused"), AC-86. Tests: `user_share_rules.rs`, `shared_scope.rs`, AZ-4680 AC-1.
**Not verified**: a real attack against a running server.

| | A: end first, then wait | B: A, and a 10 s limit for a member's save | C: leave it |
|---|---|---|---|
| Reversible | yes: no stored data, no route changes | yes | yes |
| If it is wrong | wrong data: a late write of the member commits | the same, and an honest large save on a slow server never goes through | outage: the owner cannot end the share while the editor keeps sending |
| Standard | the existing account lock; "revoke, then wait for running work" | plus a PostgreSQL setting that the code does not use yet | today's behaviour |
| Database connections and lock time | one connection, for the rest of one running save; 500 files with one name about 1 s instead of 84 s (expected, to be measured) | the same, at most 10 s | up to 30 s, then an error |
| Automation | by itself; when the wait itself fails the share has ended, and the owner sees an error and a list without the person | the same | the owner has to block the editor's account |

**Simplest alternative**: only make the name search fast. It lost because waits add up: many short saves in the queue still pass 30 s.

**What goes wrong → what happens**

| | A | B | C |
|---|---|---|---|
| the editor fills the queue | their waiting saves are refused at once when their turn comes | the same | the end fails |
| the server stops between the two steps | the share has ended; one running save may have stopped with it | the same | nothing changed |
| a save is slow for an honest reason | the end waits for it, at most 60 s in two calls | it is cut at 10 s and cannot succeed | the end waits |

**Second opinion**: agrees on the mechanism (end first, then wait for the running save, no lock on the share's row). Differs: it adds the 10 s limit and calls the faster name search "nice to have". Recommended is A with the name search, because a fast commit needs no limit that can hit an honest one.
**Priority**: simplicity, then the owner's control.
**Outcome**: asked 2026-12-17, answer: "End access first" (A). Built as AZ-4681. Measured afterwards with the same test: 500 files with one name 1.6 s instead of 84 s, 400 files 1.2 s instead of 41 s.

### D6: An editor can find out how much free storage the owner has

**Came up in**: the same security read, finding 6 (Low, Security). An editor can start uploads of different sizes and see which one is refused for lack of space.
**Outcome**: asked 2026-12-17, answer: "Accept, write it down". Nothing changes in the product; it is listed in `design.md` section 6 and in rule 9 of the contract.

### D7: A file that only has the name of a stopped upload

**Needs attention because**: a wrong choice shows a private file to other people, and what was seen cannot be taken back.
**Came up in**: the independent security read of batches 240-242, finding M1 (Medium, Security).
**Decision**: large uploads that stopped with their tab are continued by picking the files again. One button picks for all of them, and it
matched by name only. When size or date differed, the upload started again with the picked file in the target of that upload. Cameras repeat
names, so a private `IMG_0001.MOV` could go to a folder of somebody else.

**Evidence**: `web/src/pages/FilesPage.svelte` (`resumeStopped`), `web/src/lib/transfer/service.svelte.ts` (`resumeUpload`),
`web/src/lib/transfer/resume.ts` (`matchesRecord`); AC-50 asks for a restart of a file that was edited, which the row keeps.

| | A: only the same file | B: ask before sending | C: leave it |
|---|---|---|---|
| Reversible | yes: web code only, no stored data changes | yes | yes |
| If it is wrong | one more click for a changed file | a question that is clicked away | a private file in front of others |
| Standard | the rule that already decides whether an upload can go on | a dialog per file | today's behaviour |
| Automation | the button on the row stays for a changed file | the person answers for every file | none |

**Second opinion**: A, with the target named on each row. It added that two correct files picked in the other order were swapped too.
**Priority**: nobody's private file is sent by accident, then few clicks.
**Outcome**: asked 2026-12-17, answer: "Only the same file" (A). Built in AZ-4679.

### D8: Where dropped files go

**Came up in**: the same security read, finding M2 (Medium, Security). Reading a large dropped folder takes seconds, and the target was the
folder that was open afterwards.
**Outcome**: asked 2026-12-17, answer: "Fix it". The target is taken at the moment of the drop. Built in AZ-4679.

### D9: Two people with one name

**Came up in**: the same security read, finding N1 (Low). The share dialog shows names only (D2). Two accounts with one name look the same,
so a folder can go to the wrong person. Names come from the sign-in provider.
**Options**: A the date the account was made; B the sign-in address, which everybody on the server would see and not every account has; C nothing.
**Outcome**: asked 2026-12-17 (D55 in `OPERATOR_TODO.md`), answer: "account date" (A). The server sends the date only for a name that exists
more than once. Two who joined on one day are shown with the time. Built in AZ-4682.
**Not covered**: names that only look the same, for example with a Latin `a` in a Cyrillic name.
