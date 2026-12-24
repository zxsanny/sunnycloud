### D74: people get back an earlier version of a file themselves

**Needs attention because**: it reverses the written rule "no version history" (AC-8, ADR-005, `problem.md`, `restrictions.md`)
**Came up in**: the queue item "file version history" (owner, 2026-12-03), AZ-4790
**Evidence**: a replaced content already waits in `blob_gc` for `retention`, 30 days (`src/components/02_tree/src/publish_file.rs`;
`_docs/02_document/data_model.md` 6.2); quota counts current versions only; until now only the operator could restore one

| | A: show what is kept already, 30 days | B: a store of its own, with rules per file |
|---|---|---|
| What people get | every version of the last 30 days: see, download, restore | the same, plus "keep for ever" and limits per file |
| Storage | nothing new: the content is on the disk today | grows with every rule |
| Reversible | yes, no table changes | costly: a table and stored promises |
| If it is wrong | 30 days turn out too short: a setting (up to 90) | unused rules that have to be kept |

**Recommendation**: A
**Second opinion** (independent, Opus): the same design
**Outcome**: A (owner, 2026-12-24: "Yes, keep 30 days"). Nobody removes a single version for good in the first release.

### D75: who sees the versions of a shared file

**Needs attention because**: an earlier version can hold what the owner has since taken out
**Came up in**: the same item; shares and teams (ADR-020, ADR-022)
**Evidence**: `_docs/02_document/contracts/06_sharing/user_shares.md`, "Not offered under the prefix: … kept old revisions"

| | A: the owner and people who may edit | B: the owner only | C: everybody it is shared with |
|---|---|---|---|
| Teams | work as with own files | nobody can restore: a team's owner never signs in | work |
| Risk | an editor reads versions from before the share began | none | a viewer reads what was taken out |
| Reversible | yes, one check | yes | yes, but what was read was read |

**Recommendation**: A
**Second opinion** (independent, Opus): the same option A
**Outcome**: A (owner, 2026-12-24: "People who can edit"). A person who may only view gets the current version only.

### D76: no version history in a vault

**Safe to accept unread**: nothing is taken away, and it can be added when a client needs it.
**Came up in**: AZ-4796, while building it. No client ever replaces a file in a vault: the web app and the phone always add a new one
(`src/web/src/lib/vault/`, `src/mobile_vault/src/server.rs:452`, `base_revision: None`), and the desktop client leaves vaults out.
So there is never an earlier version to show. AZ-4796 was closed without code. The one who builds editing or replacing in a vault adds it.
