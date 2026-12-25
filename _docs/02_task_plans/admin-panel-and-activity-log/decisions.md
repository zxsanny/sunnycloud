# Design decisions: admin-panel-and-activity-log

Second opinion: an independent agent read the code and proposed its own design, 2026-12-25; its main claims were checked.

**Today**: the server records sign-ins, shares, public links, admin actions and repairs (`src/shared/audit/src/event.rs:31`),
with ids only, for 365 days (`src/shared/config/src/table.rs:228`). Only `sunnycloud admin` on the command line reads it.
What people do with their own files is not recorded: `02_tree` and `03_transfer` never write to the log.

## Answered by the owner, 2026-12-25: D86 A, D87 A, D88 A

### D86: do administrators see what people do with files?

**Needs attention because**: it is about the privacy of everyone on the server; what is recorded stays at least 90 days.

| | A: no | B: only in team folders | C: everywhere |
|---|---|---|---|
| What an admin sees | sign-ins, shares, public links, admin actions | also who added, changed or deleted a file of a team | every file action of every person |
| Undo | easy to add later | the display yes, records stay 90 days | as B |
| If it is wrong | "who deleted it?" has no answer | more records, about 8 points | people feel watched; labour law in companies |

**Recommended**: A now, B as the next step.

### D87: do administrators see who shares with whom?

The log holds it already; nobody sees it in the web app.
A: yes, with the people's names, never a file name, and each person reads on their Account page what admins see.
B: only public links and team changes. **Recommended**: A.

### D88: may an administrator delete another person's account in the web app? (closes G-AS-1)

A: yes, after typing the person's name; it is final. B: no, only on the server's command line; the web app deactivates.
**Recommended**: A, since a company's admin often has no access to the server itself.

## Safe to accept unread

- Readers: active administrators only, as on the other admin pages. No separate auditor role.
- The log keeps ids; names are looked up when the page is shown; a deleted person reads "Deleted person".
- 365 days stay, with the operator's setting. No export in the web app; the command line has one.
- Missing admin events are added: invites, restore, key changes, folder import, epoch bump (the role in a share is recorded already).
- A new tab "Activity": newest first; filters by person, kind and date.

**Size**: 14 points; with D88 A 17; team folders (D86 B) about 8 more.
