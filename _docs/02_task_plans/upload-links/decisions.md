# Upload links (AZ-4787 to AZ-4789): decisions before code

An upload link lets a person without an account send files into one folder. The options below come from an independent, read-only
review (Opus, 2026-12-24) of the specs and the code. Its evidence was not checked line by line yet; the ADR does that.

### D78: how much one link may take, and whether deleting a file gives the space back
**Needs attention because**: the first write access without an account; it uses the owner's storage
| | A: 10 GiB by default, counted for good | B: 10 GiB by default, deleting gives the space back |
|---|---|---|
| Effect | a link takes that much once, then it is full | a stranger can refill the folder for as long as the owner tidies it |
| Reversible | yes, B can come later | hard: people would rely on it |

The owner can set another limit for each link. **Recommendation**: A. **Second opinion**: A. **Outcome**: A (owner, 2026-12-24: "No, counted once")

### D79: is the sender's internet address recorded
**Needs attention because**: personal data of strangers
| | A: record it in the audit log, for a year like the rest of it | B: record the link and the file only |
|---|---|---|
| Effect | after abuse there is something to trace | nothing personal is kept; only "came through this link" is known |

**Recommendation**: A. **Second opinion**: leaves it to the owner. **Outcome**: A (owner, 2026-12-24: "Yes, for a year")

### D80: files of strangers are not scanned, and sync to the owner's computers
**Needs attention because**: a received program lands on synced computers like any other file
| | A: accept, with a warning when the link is made and a "received" mark | B: no upload links before there is a virus scan |
|---|---|---|

**Recommendation**: A. **Second opinion**: A. **Outcome**: A (owner, 2026-12-24: "Yes, with a warning")

## Safe to accept unread
- `share_links` gets an upload limit and counters; no second table. Both the kind and the target are checked.
- One new kind of access in the one upload pipeline. The link is the sender of its uploads, so it has its own slots and takes none of the owner's.
- A visitor is told "received" and nothing else: no ids, no conflict name, never "the content is known".
- Unfinished uploads count towards the limit; at most 10,000 files per link; 7 days by default.
- A received file is marked with its link, and the version history says "Received through an upload link".

## Corrections to the specs
1. AZ-4788 "checked on every block, as `ShareGuard` does": that guard runs at checkpoints; per block the route opens the share again.
2. AZ-4788 AC-6: say when space is released after a revoke (about a minute, by ending the link's sessions).
3. AZ-4788 AC-7: met by the limits per sender; test it, build nothing.
4. AZ-4787 AC-2: refuse the root folder too, and a folder with a live upload link must not become a vault.
5. The password grant lasts 10 minutes: a long upload through a link with a password would stop. Longer for upload links.
