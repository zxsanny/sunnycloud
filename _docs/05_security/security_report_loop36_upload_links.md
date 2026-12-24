# Security report — loop 36: upload links (AZ-4787, AZ-4788, AZ-4789)

**Date**: 2026-12-24 | **Scope**: the diff of the three tasks, read by the author and by an independent reviewer | **Verdict**: PASS_WITH_WARNINGS

| # | Severity | What | State |
|---|----------|------|-------|
| 1 | High | A stranger with one link could send so many writes at once that all of them waited for the owner's lock with a database connection each, until the server had none left for anybody | fixed: 16 places for all links of one owner, taken before the body is read; test |
| 2 | Medium | Small files could be saved twice when the answer of their save was lost and the next answers were errors | fixed: the page repeats the same save, under the same id, until it is answered; tests |
| 3 | Medium | The proxies write the address of a failed request (nginx: of every request) in their logs, and the address holds the token of the link | fixed in Caddy and in the nginx file of rig; **on rig only after the owner installs that file (N26)** |
| 4 | Low | Progress saved across a revoke kept the owner's space reserved for up to a day | fixed; test |
| 5 | Low | A stranger with a link can take all 16 places and so stop others from sending through that owner's links | accepted (ADR-027: shared places); the owner's own work has places of its own |
| 6 | Low | No virus check of what strangers send | accepted by the owner (D80); the dialog warns |

## Checked
- A visitor cannot read, list, replace or delete anything, and no answer has an id or a name of the folder.
- Bytes and files are counted under the owner's lock, in the transaction that reserves them.
- Revoke and expiry are checked again under that lock before each start, small file, saved progress and save.
- An upload is found only through its own link, not through another link or the owner's routes.
- Vaults refuse links in both directions.
- The browser stores a digest instead of the token; the token leaves the address bar; the page sends no referrer.
