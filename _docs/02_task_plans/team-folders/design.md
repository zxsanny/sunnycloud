# Team folders: design proposal

> **On hold since 2026-12-16**: the owner chose sharing in place (ADR-020, epic E-34). Spaces can later be built on its table; re-check this text first.

**Status**: model accepted by the owner on 2026-12-03 (ADR-018; D1 in `decisions.md`). Decomposed on 2026-12-03 into epic AZ-4473: 27 tasks, 94 points, waiting in `_docs/02_tasks/backlog/`. No code.
**Release**: not v1.0. `architecture.md:35` says there are no shared folders between accounts in v1.0. Decided: after the v1.0 and v1.1 tasks (owner); the release number and its order against v1.2 are not fixed.

## 1. What a user gets

- An admin creates a **space** (for example "Family" or "Accounting"), sets its storage limit and adds members.
- A member is a **reader** or a **writer** of the whole space.
- The space appears beside the member's own files in the web app, and the desktop client can pair a local folder with it.
- Removing a member, or deleting the account of whoever filled the space, leaves the content where it is.

Not in this design: rights per subfolder, user groups, members managing their own spaces, sharing a personal folder in place, vaults in a space, camera backup into a space, space browsing in the Android app (it only backs up: `components/17_android_app/description.md:35`).

## 2. Model

A space is a row in `accounts` with `kind = 'space'`, no identities and no sessions: nobody can sign in as it. It gets its own root node, feed row, quota row, blobs, jobs and share links through the creation path and the `AccountLifecycleHook`s that people's accounts already use. Every existing `account_id` column and composite key keeps its meaning: the tree that owns the row.

```
space_members (space_id, member_id, role 'reader' | 'writer', added_at)   primary key (space_id, member_id)
accounts.kind                     'person' (default) | 'space'
revisions.created_by              the person who committed, NULL for old rows
share_links.created_by            the person who made the link
upload_sessions.actor_account_id  for per-person caps and key namespacing
```

Rules:
- A space has `role = 'user'` and never receives an identity. `admin reset` invites (`data_model.md:156`, `target_account_id`) must refuse a space, otherwise a reset could make it sign-in-able. Enforce in 01 and with a database constraint.
- The admin account list shows people only; spaces have their own list (`src/components/01_identity/src/account_repo.rs:54`).

## 3. Access

Authentication does not change. Authorization gains one gate:

1. A space route (`/api/v1/spaces/{id}/…`) reads the caller's membership. No membership: 404. A reader calling a write: 403.
2. The request then runs the existing services with `account = space` and `actor = person`. `sunnycloud.account_id` is set to the space, so the row-level security policies of the tenant tables do not change.
3. Every write transaction rechecks membership and role under a row lock. `AccountGuard::ensure_active(tx, account)` (`src/contracts/src/identity/auth.rs:51`) grows to take the actor and the tree; `CommitActor` (`src/contracts/src/tree/publish.rs:17`) carries both.
4. `space_members` needs its own policy: a row is visible to its member and to its space.

Separate routes mean a client that does not know spaces can never write into the wrong tree: an old server answers 404.

**The main risk**: row-level security separates trees but knows nothing about members, so one missed membership check exposes a whole space. The gate must be one function that is the only way to obtain a space scope (a type the services require), and the two-account matrix of AC-59 gains non-member and reader actors.

## 4. Changes reaching members

- One cursor `epoch.seq` and one feed per tree, exactly as today. Nothing is merged on the server.
- The held read revalidates session **and** membership, so removal ends it within 5 s (AC-21 behaviour).
- The desktop daemon keeps one cursor per tree (`data_model.md:354`, today one per account) and one held read per tree.
- The hold cap of 4 per principal (`components/05_sync_feed/description.md:34`) would refuse personal plus four spaces. Count holds per principal and tree, cap the number of spaces per member (proposed 8), and measure under the AC-1 load before fixing the numbers.
- The web opens its realtime socket for the tree being viewed. The connection cap is 8 per account (`contracts/11_http_api/realtime.md:46`).

## 5. Uploads, quota, links

- Space storage counts against the space's limit only.
- `client_key` is unique per account (`src/migrations/20261106140000_create_transfer_tables.up.sql:28`) and the web derives it from parent, name, size and time (`components/03_transfer/description.md:57`). Two members could collide on one session: namespace `client_key`, staged keys and `commit_id` by actor.
- Upload caps are per account today (`components/03_transfer/description.md:131`). In a space they count per person, so one member cannot block the others.
- Writers may create public share links in a space. Removing a member revokes the links that member made.

## 6. Leaving and deleting

| Event | Server | Member's desktop |
|---|---|---|
| Member removed | access ends within 5 s, their links revoked, content stays | pair stops in a typed "access lost" state, local files stay, nothing is applied or sent |
| Member added again | membership row | first-sync merge, never a replay of the old cursor |
| Person's account deleted | memberships removed; space content stays | n/a |
| Space has no members left | stays; shown to the admin; never purged by itself | pairs are in "access lost" |
| Space deleted (admin, typed confirmation) | same erase loop as an account | pair stops, local files stay |
| Writer demoted to reader | writes refused | local edits are kept and reported, not retried in a loop; local deletes are downloaded again |

Owner wording needed: AC-27 ("Deleting an account removes its files") must say that files committed into a space belong to the space.

## 7. Limits the owner should know

- **Moving existing files in** is a copy: bytes are sent again and old share links stop working. A server-side move between trees costs about 8 more points (blob keys are bound to the blob id only, `components/04_blobstore/description.md:100`, so no re-encryption).
- **Mass deletes**: the desktop guard holds at 200 deletes; web and API deletes are not guarded (`adr/005_last-write-wins-with-conflict-copies.md:55`), and users have no trash. A team will want version history and trash; both are outside this design.
- **Restore from an older backup** brings back removed members and drops newer ones. The runbook must tell the operator to review memberships after a restore.
- **Admins** can add themselves to any space. Membership changes go to the audit log.

## 8. Work and size

Sizes in the unit of the task specs. Decomposed (see the epic); the load checks of this table became server wiring, because performance tests are parked.

| Slice | Work | Points |
|---|---|---|
| 1. Server | ADR, contracts, AC wording | 3 |
| | 01: schema, spaces, membership, guard, invite refusal | 11 |
| | ports, `CommitActor`, 02 write guards, author field | 8 |
| | 03: key namespacing, per-person caps | 4 |
| | 05: feed per tree, revalidation, hold cap | 5 |
| | 06 links and revoke; 08 thumbnails; 20 vault refusal | 6 |
| | 07 / 07a: admin API, limits, erase of memberships and spaces | 8 |
| | 11: space routes, authorization, realtime | 8 |
| | 12: CLI, doctor, restore | 2 |
| | AC-59 matrix, integration and load checks | 8 |
| 2. Web | space navigation, transfers, admin page | 10 |
| 3. Desktop | sync core and bindings | 5 |
| | index migration, several feeds, read-only and access-lost states | 13 |
| | pairing a space folder in settings | 3 |
| **Total** | slices 1 and 2 (usable in the browser): about 73; with desktop | **about 94** |
| Optional | server-side move from personal files into a space | 8 |

Budget 90 to 120. Order: slice 1, slice 2, slice 3. Slice 3 builds on the v1.0 desktop sync loop, whose tasks are still in `todo/` (AZ-3901 to AZ-3907).

Least certain: mirroring routes under a space prefix in the route registry; the daemon's new states; long-poll load with several holds per device.

## 9. Acceptance checks to write

1. A non-member gets 404 on every space operation and every ID parameter; a reader gets 403 on every write.
2. A removed member's held reads, uploads and links stop within 5 s.
3. Deleting the account of a space's only writer leaves every space file readable by the other members.
4. A desktop pair that loses access deletes 0 local files and sends 0 changes.
5. Two members uploading the same name and size into the same folder get two sessions and one conflict copy, never a mixed file.
6. Space usage never exceeds the space limit under concurrent commits by several members (AC-74 for a space).
