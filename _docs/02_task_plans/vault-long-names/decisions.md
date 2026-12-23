### D73: how a vault name of 256 letters is stored

**Needs attention because**: cryptography, and a format that stored data and installed phone apps depend on
**Came up in**: AZ-4779; it reopens D54, whose option C (the server stores longer names) the owner's request needs
**Evidence**: `src/vault-core/src/name.rs:18-24`; `src/shared/names/src/{name,sealed,conflict}.rs`;
`src/migrations/20261106130000_create_tree_tables.up.sql:29-30`; `src/components/02_tree/src/reader.rs:270`;
`src/mobile_vault/src/names.rs:41`

| | A: long form only for names above 104 bytes | B: long form for every new name |
|---|---|---|
| Stored name | 216 characters as today, or 1,444 | 1,444 for every new name |
| Reversible | costly: once a long name exists, readers and the wider column stay | the same |
| If it is wrong | the server learns one bit: whether a name is above 104 bytes | installed phone apps cannot read any new entry until updated |
| Standard | the seal used everywhere else in the format | the same |
| Automation | update the phone app to read long names | update the phone app before the server |

**Recommendation**: A
**Second opinion** (independent, Opus): the same option A
**Outcome**: B (owner, 2026-12-23: "Every new name"), against the recommendation. The server learns nothing about the
length of a name. The price: an installed phone app shows a new entry as unreadable until it is updated.
**Release requirement**: the phone app that reads names of version 2 ships before, or together with, the web app that
writes them. The server and its migration may go first: they accept both forms.
