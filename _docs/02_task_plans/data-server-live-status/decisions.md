# Design decisions: data-server-live-status (loop 7, AZ-4554)

## Applied without asking

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| — | none yet | | | |

## Asked

### DS-1: who may receive data server rows over the realtime socket

**Needs attention because**: authorisation (a sensitive topic). The realtime socket is a `Session` route that every
signed-in user holds. Its principal, role included, is a snapshot from the handshake, and its periodic re-check does not
look at the role. A wrong choice leaks data server names, ids, states, contact times and master key ids to a non-admin.
**Came up in**: `/problem` Phase 2 for the queue item (`queue_item.md`: "authorised as the admin routes are").
**Decision**: how the server decides, for the life of a socket, whether it may receive data server rows, and what
happens when the account stops being an admin while the socket is open.

**Evidence**
- The principal is taken once at the handshake: `src/components/11_http_api/src/realtime/mod.rs:148-155`.
- The re-check covers only liveness (not revoked, account active, not expired), not the role:
  `src/components/01_identity/src/authenticator.rs:38-44`, `:100-116`; contract `realtime.md:59`.
- 21's admin check reads the actor it is given, not the database: `src/components/21_data_server/src/enrolment/mod.rs:281-287`.
- Changing the role does not end sessions (`src/components/01_identity/src/accounts.rs:195-209`); disabling the account
  does (`accounts.rs:225-233`). Contract `_docs/02_document/contracts/01_identity/account_admin_and_guard.md:21` says
  nothing on sessions for `set_role`.
- Admin REST routes check `Scope::Admin` on every request (`src/components/11_http_api/src/auth/layer.rs:63`), through a
  session cache of at most 3 s (`src/shared/config/src/table.rs:122`).
- Role changes come from the admin page and the CLI (`src/components/07_admin/src/user_admin.rs:79-84`,
  `src/server/src/identity_commands.rs:51-60`). Test doubles of `set_role`: `07_admin/tests/support/accounts_double.rs:114`,
  `doubles.rs:36`, `delayed_accounts.rs:45`, `purge_support/recording.rs:158`, `01_identity/tests/account_finalize.rs:123`.
- Checks that name it: AZ-4530 AC-5 (admins only), AZ-4520 AC-7 (status admin only), `queue_item.md:31`.

**Not verified**: whether the phone app's sign-in yields a session (then a demoted user's phone signs in again too);
whether the admin page resends an unchanged role on every save (then only a real change may end sessions).

| | A: re-read the role on the socket | B: a role change ends the browser sessions |
|---|---|---|
| What happens | The tab asks to watch; the server checks admin then. On every look (each few seconds) it also reads the account's current role; not admin → the rows stop with an "ended" frame. Sessions are untouched | Changing an account's role ends that account's browser sessions (not device tokens) in the same transaction, only when the role really changes. The tab asks to watch; the server checks admin then, and before every push the existing session check runs; a demoted admin's socket closes 4401 and the browser goes to sign-in |
| Reversible | yes: code and contract only | yes: code and contract only; no data change |
| If it is wrong | a missed re-read leaks rows to a demoted admin until the socket closes | a missed revoke leaks rows to a demoted admin until the socket closes; same guard test |
| Standard | own: a new role read on the identity port (`PrincipalRevalidator` or a new method), its cache and doubles | existing: `session_repo::revoke_all` (`accounts.rs:51`), `revalidate`, close 4401; OWASP session management: renew the session on a privilege change |
| Critical resource | none named | none named |
| Automation | by itself | by itself |
| Who notices | nobody: a demoted admin's tab just stops updating | the person whose role changes signs in once more (promoted or demoted); a CLI promote or demote signs them out |

**Simplest alternative**: check admin once when the tab asks, nothing more. Lost: a demoted admin's open tab keeps
getting rows for as long as it is open, while the admin routes stop within 3 s.

**What goes wrong → what happens**

| who or what is wrong | A | B |
|-----------------------|---|---|
| A demoted admin with the tab open | rows stop within one look (a few seconds) | socket closes 4401 within the cache bound (≤3 s); same as REST |
| A code bug: the admin check at watch missing | every signed-in user who sends the frame gets rows (leak); test refuses a non-admin | same; same test |
| A code bug: the re-check missing | demoted admin gets rows until reconnect (late, no bound) | same, if the revoke is skipped |
| An attacker without admin forges the watch frame | refused | refused |
| The operator promotes someone | admin tab works at once after reload | the person signs in again first |

**Recommendation**: B, decided by the simpler option: it reuses the revoke, the session check and close 4401 that
exist, and keeps one authorisation rule for every route and socket (a live session's role never changes).
**Second opinion**: B (role change ends the account's web sessions; admin check at watch; session check before each
push): differs from the session's first draft, which was A; it convinced the session.
**Outcome**: asked 2026-12-19, answer: "Role change signs out (Recommended)"

### DS-2: how the Data servers tab gets live rows

**Needs attention because**: a new wire format (released frames never change their field list, `realtime.md:78`), and
a choice of mechanism with different behaviour for changes that write no row.
**Came up in**: `/problem` Phase 2 (`queue_item.md:29-36`, "decide with AZ-4520's status view before building").
**Decision**: how the tab says it wants rows, what the frames carry, how the server learns that a row changed, and
what happens when pushes are lost.

**Evidence**
- Rows change in 21: `enrolment/repo.rs` (add, join, rotate, revoke, contact at most every 30 s `:53-58`, mint,
  promote) and `delivery/key_repo.rs` CONFIRM; about nine call sites (`enrolment/mod.rs`, `enrolment/auth.rs`,
  `delivery/mod.rs`).
- `needs_new_enrolment` is computed from the database epoch at read time (`enrolment/mod.rs:212-224`); the CLI
  `admin epoch-bump` (`src/server/src/maintenance_commands.rs:30`) changes it without writing any data server row.
- Precedents: `ThumbNotifier` broadcast (`realtime.md` "What the server builds" 3); the per-socket timed look of a
  shared folder, `shared_recheck` 2 s (`realtime/shared.rs`, `realtime.md:188`); the feed's safety recheck.
- Consumers: `DataServersTab.svelte:25-33`, `DataServerGate.svelte:62-66` (re-reads the gate whenever the list
  changes), web `lib/realtime/` (frames, schemes, client replay `client.svelte.ts:159-168`), `realtime.md` frame table
  and test plan, `session.rs` (412 lines) and `frames.rs` (466 lines): new code goes in a new file.

| | A: events from 21 | B: the socket looks every 5 s |
|---|---|---|
| What happens | A new port like `ThumbNotifier`: 21 announces a data server after each write (about 9 places); each watching admin socket pushes that row at once; on a lost event it sends all rows again | While the tab watches, the socket reads the same list the REST route reads, every 5 s, and pushes only rows that differ from what it sent last; on watch it sends all rows |
| Frames (both) | client `WatchDataServers` (fixed width: start, stop); server `DataServerRow` (one full row as the REST item: id, name, state, added/enrolled/revoked/contact times, confirmed key ids, needs new enrolment); a new admin block of numbers | same |
| Delay | under 1 s | at most 5 s (last contact itself moves only every 30 s) |
| Changes with no row write (epoch bump, a later clock-made "no contact") | missed until the tab is reopened | seen within 5 s |
| Reversible | costly: frames frozen once released (both) | costly: same |
| If it is wrong | a forgotten hook in a future write leaves a row stale, silently | a diff that compares too few fields leaves a row stale; test: pushed row equals the REST item |
| Standard | existing pattern (`ThumbNotifier`), a new primitive | existing pattern (`shared_recheck`), no new primitive |
| Cost | nothing while no event | two short reads per 5 s per open admin tab, only while it is open |
| Automation | by itself | by itself |

**Simplest alternative**: B. A lost because it adds a port and nine hooks that every future write must remember, and
still misses changes that write no row.

**Not a client poll**: in both, the browser asks nothing on a timer; the server pushes data frames. B's timer is the
server reading its own database, as the shared-folder look and the feed's safety recheck already do.

**Key gate panel (both)**: the gate is re-read only when a pushed row changes state or confirmed keys, never on a
last-contact move.

**Recommendation**: B, decided by automation: it catches every source of change by itself, with no hook to forget.
**Second opinion**: B (per-socket look and diff, no write hooks): differs from the session's first draft, which was A
(the queue item's suggestion); it convinced the session.
**Outcome**: asked 2026-12-19, answer: "Server looks every 5 s (Recommended)"
