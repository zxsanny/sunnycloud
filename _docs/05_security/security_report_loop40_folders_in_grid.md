# Security audit — loop 40, the folders of the photo grid

**Date**: 2026-12-24
**Scope**: the uncommitted diff on `8e6b32e5` in `src` (listing in 02, two routes in 11, the web store). Lite escalated on T3: more than 8 source files.
**Verdict**: PASS, one Low

| Area | Result |
|------|--------|
| Input | `kind` is compared with the one word `folder`; anything else is a 400 for that field (test in `datapath/tree.rs`). It chooses between four constant statements and never enters SQL |
| Who may read | Unchanged: the same `PgTreeReader::list` checks the account, and for a share the reach of the scope; the folder-only statement has the same account and vault filters. Tests in `shared_scope.rs`: ids outside the share answer as a random id, a vault is left out |
| What it tells | Only rows the listing without `kind` already gives to the same person |
| Size of an answer | The same limits: default 1,000, clamped to `listing_max_limit` |
| Load | Low, below |
| Secrets, logs, dependencies, edge | Unchanged |

**Low**: with `kind=folder` the database looks at every entry of the folder, not only at one page. Measured on a
temporary table with the same key index, 100,000 rows and 2 folders: 39 ms, against 2 ms for an ordinary page. The web
app asks once per opened folder of more than 200 entries. No index is added; if folders of a million entries appear, a
partial index on `(parent_id, name_key) WHERE kind = 'folder'` is the fix.

Open `revisit-security` rows about sharing (`user-sharing/decisions.md`: the check in 02 is the only barrier): this loop
adds a read that goes through that same check, with its own tests; the rows stay as they are.
