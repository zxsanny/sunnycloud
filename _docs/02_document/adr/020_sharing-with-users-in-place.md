# ADR-020: Users share files and folders in place, through a sharing table

- **Status**: Accepted
- **Date**: 2026-12-16
- **Deciders**: the project owner
- **Supersedes**: ADR-018 (as the way users share; a space may later be built on this table)
- **Superseded by**: —

## Context

Every file belongs to one account and is reachable only by that account (ADR-014). Sharing between users is by public link to a single file. ADR-018 answered "folders for several people" with separate spaces: an admin sets them up, files are copied in, about 94 points. The owner asked for something simpler (2026-12-16): share one's own file or folder with another user, who may view or also edit it.

## Decision

A row of `node_shares` says that one user (`member_id`) may view or edit one file or folder of another account. The other user's requests use their own address prefix, `/api/v1/received-shares/{share_id}/…`. The services run with the owner's account, and the tree component checks inside its own transaction that each item is the shared one or lies below it. The owner's storage is charged; the person who acts is recorded.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| Team spaces (ADR-018) | More to build, an admin has to set up each one, and existing files must be copied in. Not excluded for later. |
| Check only where the request arrives | A save follows `base_revision` to its file whatever the folder in the request, so one unchecked id would open the owner's whole account. |
| Shared items on the existing routes | Their rule is "the account comes from the caller, a foreign id is a 404" (AC-59); deployed clients rely on it. |

## Consequences

### Positive

- People share what they already have; nothing is copied.
- The routes for a person's own files, and every deployed client, stay as they are.
- A team space can later be an account nobody signs in to, whose top folder is shared through this table.

### Negative

- Row-level security does not protect the owner's other files from a member: the check in 02 is the only barrier (`revisit-security`).
- Deleting the owner's account removes the files for everyone.
- An editor's change is final for users: there is no trash, and the owner's desktop app applies it.
- A restore from an older backup brings back ended shares.

### Neutral / Open

- Shared folders do not sync to the other person's computer.
- Signed-in users can see each other's names, to pick a person.

## Evidence

- `_docs/02_task_plans/user-sharing/design.md` and `decisions.md` D1, D2 (consumers, what can go wrong, independent second opinion, the owner's answers)
