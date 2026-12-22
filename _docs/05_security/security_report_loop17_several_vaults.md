# Security Audit Report — Several vaults per account (loop 17)

**Date**: 2026-12-22
**Scope**: the diff of AZ-4754: the migration, the vault service and its list route, what a browser remembers of vaults, the switch
between vaults in the web app, the Vaults pages. Planned as `full`: vault keys and what a browser trusts. Done by the building
agent and by an independent one that read the code without the author's view.
**Verdict**: PASS_WITH_WARNINGS

| Severity | Found | Open |
|----------|-------|------|
| High | 1 | 0 |
| Medium | 2 | 0 |
| Low | 4 | 1 (accepted) |

## Findings

| # | Severity | Finding | State |
|---|----------|---------|-------|
| 1 | High | The person's "yes" to an unknown or restored vault stayed valid after the vault had opened, so an older header offered later on the same page opened without a warning | Fixed: the word counts for one opening |
| 2 | Medium | Leaving the page while a recovery key was made or shown lost the key without a word (partly older than this loop) | Fixed: a banner names the vault until a new key is saved |
| 3 | Medium | Late answers about one vault (a failed create, a wrong passphrase) ended or marked the vault the person had gone to | Fixed: every answer is checked against the vault on the page |
| 4 | Low | A newer record of the same vault under another key was not looked at | Fixed: the newest record of a vault decides, and one is kept |
| 5 | Low | The phone calls the next vault "changed" after the oldest one was erased for good | Accepted: it refuses, it does not open; backlog `phone-list-of-vaults.md` |
| 6 | Low | The address kept the folder's id after "Change the passphrase" in the share dialog | Fixed |
| 7 | Low | No test of moves between two vaults of one account, nor of a share next to a second vault | Fixed: `vault_moves.rs`, `shared_vault.rs` |

## Open for the owner

What a browser does with a vault it has not seen while it knows others (`multiple-shared-vaults/decisions.md` V4). Built: it asks once.

## Checked and sound

- Every statement of the vault service names the account. Another account's vault root answers like an unknown one.
- A share finds its vault by its own root folder; the reach query compares the exact vault id; a move between two vaults is refused.
- Leaving a vault ends the worker that holds its keys and clears names, header and record. No path puts a file into another vault.
- No new dependency, no new route, no change of the vault format or the vault core.

## Limits

- A made-up vault under a new id gets a question, not a refusal. On the web a hostile server also serves the page (D53).
- One passphrase given to two vaults opens both for everybody one is shared with. The form tells people to use different ones.
