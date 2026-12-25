# Batch report: loop 41, AZ-4824 and AZ-4825

**Date**: 2026-12-25 | **Tasks**: AZ-4824 (5 points), AZ-4825 (3 points)

| task | what | state |
|------|------|-------|
| AZ-4824 | The server asks Google every 6 hours whether a person's sign-in is still good; a definite no ends every sign-in | done |
| AZ-4825 | The admin page says for each person: confirmed, refused or not checked, with "Let back in" | done |

One migration (table `provider_sign_in_grants`, one more end reason). Two settings: `sign_in_check_interval`, `oidc_sign_in_check`.
Both have defaults. No new dependency.

## Discovered during implementation

| what | outcome |
|------|---------|
| An active account had no button that could clear a refusal | "Let back in" (D84) |
| A desktop could be approved with a session that had just ended | closed: such a session approves nothing |
| Kept tokens did not follow a change of the master key | each check seals them anew |
| Google does not document how it answers for a *suspended* person | N30, needs a real Workspace test person |
| `cargo run ... sunnycloud openapi` leaves the vault out of the API snapshot; `openapi_diff print` is the right command | gotcha |
