# ADR-018: Shared folders are separate spaces, each owning its own tree

- **Status**: Superseded
- **Date**: 2026-12-03
- **Deciders**: the project owner
- **Supersedes**: —
- **Superseded by**: ADR-020 (2026-12-16)

## Context

Every file belongs to one account, which has one tree, one change feed and one quota; row-level security separates accounts (ADR-014). Sharing between users is by public link only, and v1.0 has no shared folders (`architecture.md` § 2). Families and teams need folders that several users see, change and sync.

## Decision

A shared folder is a **space**: a row in `accounts` of kind `space`, with no identity and no sign-in, owning its own root, feed, quota, blobs, jobs and links. Users are members of a space as reader or writer of the whole space; an admin creates spaces and manages members. The server checks membership, then runs the existing services with the space as the owning account and the person as the actor.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| Grant on a folder inside a person's tree | Row-level security and every read would need subtree evaluation, members would read a filtered feed of the owner, the owner's quota would be charged, and deleting the owner would delete the team's content. |
| Per-member copies kept in step by the server | Multiplies storage and adds a second sync engine on the server. |
| One sign-in shared by the team | No read-only role, no removal of one person, no record of who changed what. |

## Consequences

### Positive

- Content stays when a member leaves or their account is deleted.
- Existing tenant, feed, quota and erase mechanisms are reused; personal trees and clients that do not know spaces are unaffected.

### Negative

- Row-level security does not know members: the membership check is the only barrier between a user and a space (`revisit-security`).
- Existing personal folders cannot be shared in place; content moves in by copy until a cross-tree move exists.
- Clients keep one cursor and one held read per tree, so the per-principal hold cap must change.
- A restore from an older backup restores older memberships; the operator must review them.

### Neutral / Open

- The release that carries spaces is not decided. Until then no acceptance criteria, contracts or tasks change.
- AC-27 needs wording: files committed into a space belong to the space.

## Evidence

- `_docs/02_task_plans/team-folders/design.md` (model, access, sizes)
- `_docs/02_task_plans/team-folders/decisions.md` D1 (consumers, what can go wrong, independent second opinion)
