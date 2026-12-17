---
kind: queue-item
order: 520
source: cumulative review of batches 240-242, finding N1 (independent security reader)
origin: review
severity: low
depends_on: []
status: blocked
blocked_on: D55 (owner: what is shown beside a name)
created: 2026-12-17
---
# When sharing, two people with the same name must be told apart

## Problem
The list in the share dialog shows people by their name only (owner decision D2, "from a list of names"). Two accounts with one
name look the same, so a folder can be shared with the wrong person. The name is taken from the sign-in provider when the account is
made and never changes here. At most providers people choose it themselves, so the same name can also be used on purpose.

## Outcome
When a name appears more than once among the people of the server, each of them is shown with something that tells them apart. A name
that appears once looks as it does today.

## Code sections
`src/web/src/pages/files/share/PeopleSection.svelte` (list and field), `src/components/01_identity/src/account_repo.rs`
(`FIND_PEOPLE`, `DESCRIBE_PEOPLE`), `src/components/11_http_api/src/registry/user_shares/`.

## Acceptance checks
Two accounts with one name: the list shows two entries that differ, and the share goes to the one that was picked.

## Needs
A decision of the owner before the build: what to show. The sign-in address tells people apart best, but everybody on the server would
see it, and an account has one only when the provider gave a checked one. The date the account was made shows less and says less.

## Constraints
No new table. What is shown to other people is part of the decision, not of the build.
