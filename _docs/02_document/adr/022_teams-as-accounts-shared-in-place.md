# ADR-022: A team is an account nobody signs in to, whose folder is shared with its people in place

- **Status**: Accepted
- **Date**: 2026-12-22
- **Deciders**: the project owner
- **Amends**: ADR-020 (a share's owner may be a team account; its people are members of that share)
- **Supersedes**: ADR-018 (team spaces with their own membership table)
- **Superseded by**: —

## Context

The owner registers family members and wants them to work in common folders that belong to nobody in particular
(chat, 2026-12-21: "I think team spaces it is"; "Where can I setup team on ui?"). In-place sharing (ADR-020) lets a user
share an own folder, but the folder goes when that user's account is deleted. ADR-018 planned spaces with a second
membership table and a second access check (27 tasks, AZ-4474..4500). D56 (`_docs/02_task_plans/team-spaces-replan/`)
chose to build teams on the sharing that exists.

## Decision

A team is a row of `accounts` with `kind = 'team'`. It is made with the same account lifecycle hooks as a person's
account, so it has its own tree, quota row and feed; no identity is ever bound to it, so nobody signs in to it. Its tree
holds one folder named after the team. An admin adds a person by granting them `viewer` or `editor` on that folder
through `node_shares`: access, authorship, uploads and live updates are those of in-place sharing, with its one check in
02. The team's files count in the space everyone shares (AZ-4733). Deleting a team is an account deletion.

01 keeps teams out of what lists people: the admin user list, the people picker and the sign-up count; a re-bind invite
for a team is refused at redemption.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| Team spaces as in ADR-018 | A second membership table and access check beside `node_shares`, each the only barrier; about twice the work. |
| The admin shares an own folder | Works today, but the files go with the admin's account and belong to one person. |
| Share the team account's root | Would change the rule of 06 and 02 that the top folder is never shared; one folder below it needs no change. |

## Consequences

### Positive

- One access check for every shared item, and the team pages of members are the existing "Shared with me" pages.
- A member's leaving or deletion leaves the team's files in place.

### Negative

- An admin manages every team; members cannot add people themselves.
- A team folder does not sync to computers yet, as no shared folder does (ADR-020).
- Restoring an older backup brings back removed people, as for any share.

## Evidence

- Code: `src/components/01_identity/src/teams.rs`, `src/components/07_admin/src/team_admin.rs`, migration
  `20261222090000_add_identity_account_kind`.
- Test: `src/server/tests/pipeline_team_folder.rs` (real server: create, add, save, remove, the file stays, delete).
