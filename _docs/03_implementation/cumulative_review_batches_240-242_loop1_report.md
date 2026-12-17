# Cumulative Review: batches 240 to 242 (loop 1)

**Date**: 2026-12-17
**Range**: `e67a5512..` this commit (sharing with users: the end of a share at once, the people dialog, "Shared with me", editing in the web app)
**Verdict**: PASS_WITH_WARNINGS

Each batch had its own review (`batch_240`, `batch_241`, `batch_242`). An independent reader went through the whole range for security,
as AZ-4681 asked for (`revisit-security`).

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| M1 | Medium | Security | `web/src/pages/FilesPage.svelte` | A private file with the name of a stopped upload could be sent into somebody else's folder | owner 2026-12-17 (D7), fixed in batch 242 |
| M2 | Medium | Security | `web/src/pages/FilesPage.svelte` | A large drop went to the folder that was open after it had been read | owner 2026-12-17 (D8), fixed in batch 242 |
| L1-L4 | Low | Bug | `web/src` | See findings 3 to 6 of `batch_242_loop1_review.md` | fixed in batch 242 |
| N1 | Low | Spec-Gap | `web/src/pages/files/share/PeopleSection.svelte` | People are shown by name only. Two accounts with one name cannot be told apart when sharing | open, carried forward |

No Critical or High finding, and none on the server. The reader ran nothing; every finding was checked in the code before it was acted on.

## Cross-batch checks

| Check | Result |
|---|---|
| The end of a share (AZ-4681) | Every write of a member that was followed takes the owner's account lock and then reads the share again. `end` commits first and waits for that lock after. No write was found that commits after `end` returns, and no lock cycle |
| One tree per request | The page, the upload Worker, downloads and the live connection take their addresses from one place each, with the share id |
| The same rule in two places | Access is decided by the server. The web app reads the role only to choose what it offers |
| Own files and shared files | One page, one store, one upload queue. No copy for shared folders |
| File length | All files of the range are within 500 lines |
| Migrations | None in this range |

## Carried forward

- N1 above. Backlog: `_docs/02_tasks/backlog/tell-same-names-apart-when-sharing.md`; the owner decides what is shown.
- A person can occupy all database connections with requests that wait for a lock. Backlog:
  `_docs/02_tasks/backlog/waiting-requests-per-person.md`.
- Space reserved by a former member's uploads stays up to 24 hours; no limit on the number of items shared with one person.
- An item that is moved out of the open shared folder between two looks stays on that page until the folder is opened again.
- A video's badge is cut off in the 40 px pictures of a list, in the own files as well.
