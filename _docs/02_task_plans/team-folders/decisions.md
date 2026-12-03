# Design decisions: team folders

## Asked

### D1: what owns a shared folder

**Needs attention because**: it is authorization, it changes a stored format that deployed clients depend on, and changing the model later needs a data migration and new clients.
**Came up in**: chat, 2026-12-03: design and size team folders.
**Decision**: today every file belongs to one account with one tree, feed and quota (`_docs/02_document/data_model.md:123`), and sharing between users is by public link only (`_docs/02_document/architecture.md:35`). Several users must see and change the same files and sync them.

**Evidence**: `src/contracts/src/identity/auth.rs:51` (guard takes one account); `src/contracts/src/tree/publish.rs:17` (`CommitActor` has one account); `src/components/05_sync_feed/src/change_feed.rs:72` (feed reads `principal.account_id`); `_docs/02_document/components/05_sync_feed/description.md:34` (hold cap 4); `src/migrations/20261106140000_create_transfer_tables.up.sql:28` (`client_key` unique per account); `_docs/02_document/data_model.md:156` (`admin reset` binds an identity to an account); `_docs/02_document/components/14_desktop_daemon/description.md:93` (one cursor per account); `_docs/00_problem/acceptance_criteria.md:89` (AC-27).
**Not verified**: the code of 06 and 08, web file and transfer pages, the settings app, doctor and quota recompute over accounts, `admin restore --account` with a space id, the vault HTTP contract, AC-65 and AC-73 for spaces, long-poll load.

| | A: separate shared space | B: grant on a folder inside a person's tree |
|---|---|---|
| Reversible | costly: a change of model needs a data migration and new clients; roles and a move operation can be added later | costly: the same, plus a new feed contract |
| If it is wrong | leak: a missed membership check exposes one space; a bad writer can overwrite it (operator restore within retention) | leak: a wrong subtree rule exposes the owner's personal files; data loss when the owner's account is deleted |
| Standard | reuses the account tenant, feed, quota and erase mechanisms; "team drive with members" is common practice (not researched); account row as space is our own | per-folder grants are common practice; the filtered feed on our `seq` is our own |
| Critical resource | none named | none named |
| Automation | sync by itself; manual: admin creates the space and manages members, user pairs a folder, operator reviews memberships after a restore | sync by itself; manual: owner grants, user pairs, operator reviews grants after a restore |

**Simplest alternative**: one shared sign-in for the team. No code, but no read-only role, no way to remove one person, and no record of who did what.

**What goes wrong → what happens**

| who or what is wrong | A | B |
|---|---|---|
| a code bug skips the access check | one space readable by a non-member | another user's tree readable |
| a node is moved out of the shared part | cannot happen without a copy | member's feed silently loses it unless a tombstone is synthesised |
| the creator's account is deleted | space unchanged | everyone loses the content |
| the daemon reads "access gone" as "deleted" | local files trashed unless the typed state exists | the same |
| restore from an older backup (server behind) | removed members regain access, newer ones lose it | the same for grants |
| a wake-up is lost | members late until the safety recheck | the same |

**Recommendation**: A, decided by safety (nothing is lost when a person leaves) and then the simpler design (existing mechanisms extended).
**Second opinion**: a space as an account row of kind `space`, whole-space reader or writer, managed by an admin: agrees. Its detail differences from the first draft (two roles instead of three, admin-managed only) are taken into `design.md`.
**Outcome**: asked 2026-12-03, answer: "Yes, separate spaces" (A).
**Flagged**: `revisit-security`: the membership gate is the only barrier between users inside a space (`design.md` section 3); no task spec exists yet. Recorded in ADR-018.
