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
