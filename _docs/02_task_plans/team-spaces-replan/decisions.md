# Team spaces: re-plan on in-place sharing? (D56)

**Status**: decided A, 2026-12-21 (asked 2026-12-19) · **Label**: needs attention (authorisation: who reaches whose files; 27 queued tasks)

## Situation

- The work queue's next items are the Team spaces epic AZ-4474..AZ-4500 (27 tasks, about 94 points, queued 2026-12-03,
  commit b33a159c). They follow ADR-018 "team spaces as accounts" with their own membership table and gate
  (AZ-4476, AZ-4477). `AZ-4474_space_contracts_acceptance.md:78`: "ADR-018 is the model; changing it needs a new ADR."
- ADR-018 is Superseded by ADR-020 (`adr/018_team-spaces-as-accounts.md:3`). `restrictions.md:7`: "Team spaces (ADR-018)
  are on hold; they can be built on the same table." `adr/020_sharing-with-users-in-place.md:31`: "A team space can later
  be an account nobody signs in to, whose top folder is shared through this table." `user-sharing/design.md:56-58` sketches
  that growth (space accounts and their admin, one feed per tree, desktop sync).
- In-place sharing (ADR-020) and shared vaults (ADR-021) are built. ADR-021:16 records the owner's wish to build shared
  vaults "now, before team spaces"; the owner's order of 2026-12-19 was team spaces, then the iOS vault.
- Built as written, the epic adds a second membership table and a second access check next to the `node_shares` check of
  02, each "the only barrier" (AZ-4477 vs ADR-020 Negative), and AZ-4485 refuses vaults in spaces on ADR-007's single
  owner, which ADR-021 amended.

## Options

| | A: re-plan on in-place sharing | B: build the 27 tasks as written | C: put team spaces off, iOS vault next |
|---|---|---|---|
| What happens | New ADR amending ADR-020: a space is an account nobody signs in to, its top folder shared through `node_shares`; the 27 specs retired (kept), a new smaller decomposition | ADR-018 brought back; two access models side by side | Epic stays parked; the queue moves on |
| Reversible | yes: only specs change until new tasks land | costly: second table, gate and routes in the schema | yes |
| If it is wrong | a member reaches past a space root: the same single check as today | two gates to keep in step; a gap in either leaks files | nothing; the feature waits |
| Standard | extends the built sharing (check, routes, author, upload keys) | own second mechanism | — |
| Cost | about 3-5 points to re-plan; new epic estimated 45-55 points (not verified) | about 94 points, plus the 3 company items built on it | 0 now |
| Manual steps | owner answers the remaining design questions (who creates a space, whether space content outlives members, desktop sync); 27 Jira issues closed or relinked | ADR-018 un-superseded, `restrictions.md:7` changed | none |

**Recommended: A**, decided by "an option that keeps one access check wins" and then simplicity: it reuses what is built
and roughly halves the work. **Second opinion** (independent agent, Opus, 2026-12-19): reached the same option; it also
noted that AC-89 was stale after ADR-021 (fixed the same day) and that the three company items
(`file-history-and-trash`, `departed-staff-access-removal`, `admin-panel-and-activity-log`, `depends_on` AZ-4492, AZ-4495,
AZ-4500) must be re-pointed when the epic is retired.

## Answer

A (owner, chat, 2026-12-21: "I think team spaces it is"). Design: `../team-pool/design.md`.
