# Security audit — loop 34, version history (AZ-4792 to AZ-4795)

**Date**: 2026-12-24
**Scope**: the uncommitted change of loop 34 on `a33ad53d`: contracts, 02, 11, 22, the web app
**Verdict**: PASS, no finding

| Area | Result |
|------|--------|
| Who may read old content | The owner, and members with the right to edit (D75). `retained_ok` is set only after 02 has answered that this caller may have this version of this file |
| Another account | Every statement names the account; the access matrices of 11 cover the new routes; 404 as for any file |
| A viewer | 403 on the list, the content and the restore, on the real server too |
| A share that ends, or a role that is lowered, during a restore | The role is read again inside the transaction |
| A revision id of another file | `NotFound`: node and revision are matched together |
| `file_in_use` | Answered only after the caller's right to the version, so it tells a stranger nothing |
| Quota | Growth is booked in the same transaction; a refusal rolls back |
| Deleted for good | A version whose content is due is neither listed nor opened |
| Cross-site requests, downloads | The guards and the response headers of the existing routes |
| Vaults | No client makes a second version there; the content would be ciphertext |
| Secrets, logs, dependencies, tables | Unchanged |

Accepted by the owner (D75): an editor can read what the owner took out of the file in the last 30 days.
