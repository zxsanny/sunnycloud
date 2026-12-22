# Set up teams on the admin page

**Task**: AZ-4736_team_setup_on_the_admin_page
**Name**: Team setup on the admin page
**Description**: Admin, Teams: create a team, add people as viewers or editors, remove them, rename or delete it.
**Complexity**: 8 points
**Dependencies**: AZ-4735
**Component**: 01 identity, 07 admin, 11 http api, 12 server, web
**Tracker**: AZ-4736
**Epic**: AZ-4473

## Problem
Owner, 2026-12-21: "Where can I setup team on ui?", "Why there is NO team setup in the UI yet?????". The queue item
`team-folders-on-sharing` (D56 A) was not built.

## Outcome
ADR-022: a team is an account of kind `team` nobody signs in to; its one folder is shared with its people through
`node_shares`. People find it under Shared with me.

## Acceptance Criteria
**AC-1**: A person added to a team sees its folder under Shared with me and can view or edit it by role; someone outside gets 404.
**AC-2**: Removing a person ends access at once; the folder and its files stay.
**AC-3**: Nobody can sign in as a team; teams are not listed as people or users and do not count against the sign-up limit.
**AC-4**: Only an admin creates, changes or deletes teams.

## Not in this task
Adding a person to a team from an invite; desktop sync of team folders; members managing their own teams.
