# Design decisions: storage-machines-of-members (loop 14)

The option tables were drafted before the independent checks came back; each check was given the situation only.

**Parked 2026-12-22**: the owner, asked whether to build it: "wait, family members just see and use my data". The answers below hold only if lending is taken up again.

**Taken up again 2026-12-22**, after an example of what it means. The owner: "aha, that's a nice feature. And all disks would be available under the 1 team? implement it". All disks form one team space. The answers below hold.

## Asked

### D1: what a storage machine is on the main server
**Needs attention because**: authentication; a mistake hands a member's computer the master key.
**Decision**: joining as a data server delivers the sealed key ring and a replication login (`21_data_server/description.md` section 3, Join and Key delivery).

| | A: its own table, token kind and routes | B: a role column in `data_servers` |
|---|---|---|
| Reversible | costly: enrolled machines join again | costly: the same |
| If it is wrong | the new routes leak encrypted bytes | leak: one forgotten role check hands out the key ring |
| Standard | the precedent of the worker and data server tokens | extends the existing table |
| Critical resource | none named | none named |
| Automation | by itself; one join code | by itself; one join code |

**Recommendation**: A, decided by no leak.
**Second opinion** (independent agent, Opus, 2026-12-22): the same option: agrees. `delivery/key_repo.rs:14` seals the ring to any enrolled row,
`enrolment/mod.rs:178` always creates a replication login; a forgotten filter fails open.
**To build in**: only files assigned to this machine are listed and handed out; an offer's length is checked against the record on the
first piece (today `copy/intake.rs` trusts the sender's `stored_len` until the last piece); ranges are required and small, because an
open stream is not cut by a revoke (`11_http_api/src/registry/data_server/handlers.rs:89`); the token of a disabled or deleted person's
machine is refused; the database epoch check stays; join code prefixes differ, so each join refuses the other's code.
**Outcome**: asked 2026-12-22 (D67), answer: "A separate kind" (A)
**Flagged**: `revisit-security`, cleared 2026-12-22, `_docs/05_security/security_report_loop14_lent_computers.md`

### D2: how a copy is proven without the key
**Needs attention because**: a stored format, and in the later step a wrong proof loses files.

| | A: SHA-256 of the stored bytes on the main server, plus random range questions while it holds its own file | B: compare against the main server's own file only, nothing stored |
|---|---|---|
| Reversible | yes: an additive column | yes |
| If it is wrong | a false copy counted: data loss in step 5 | the same, and nothing to compare with once the main file is gone |
| Standard | common (Tahoe-LAFS, Storj audits) | common |
| Critical resource | none named; one read of the 300 GB already there | none named |
| Automation | by itself, in the background | by itself |

**Second opinion** (independent agent, Opus, 2026-12-22): differs. No digest on the main server: a fresh random key per question, the machine
answers with a keyed hash over its whole file, the main server computes the same from its own file while checking every chunk; later it asks
for random chunks and opens them with the file's key. A stored digest can be remembered by a machine that deleted the file, costs a
migration and a read of all existing files, and cannot be made while uploading (`writer/block.rs:131` writes out of order).
**Recommendation**: C, the check's option; the session changed its mind. Decided by no loss of data, and simpler (nothing stored).
The hash is HMAC-SHA-256, already used in 21. A machine keeps a digest of its own to find its own bit rot.
Before the main server ever drops a file (later step) both machines are asked again; a stored date is never enough.
**Outcome**: asked 2026-12-22 (D68), answer: "Random questions" (the check's option)
**Flagged**: `revisit-security`, cleared 2026-12-22, `_docs/05_security/security_report_loop14_lent_computers.md`

### D3: copies on a machine that is off when an account or a file is deleted
**Needs attention because**: it changes the promise of AC-27.

| | A: the file's key is destroyed on the main server in time; the unreadable bytes go when the machine reconnects | B: deletion is unfinished until every machine confirmed |
|---|---|---|
| Reversible | yes | yes |
| If it is wrong | leak only with an old database copy and the master key together | a lost laptop keeps a deletion open for ever |
| Standard | crypto-erasure | own rule |
| Critical resource | none named | none named |
| Automation | by itself | manual: the admin removes the machine |

**Second opinion** (independent agent, Opus, 2026-12-22): the behaviour of A, more exact: agrees. The main server records each copy it hands out
until the machine confirms its erasure; account deleted: erased at the next contact; single file: 30 days after the main server removed it, with
the mass-deletion stop of D12; revoked machine: only "erase everything" is answered. A machine never erases because of a refusal or a missing row.
"Keys are destroyed within 15 min" is too strong: dated database copies hold them 37 days, backups longer.
**Recommendation**: A in that form, decided by automation. AC-27, the privacy page and the account deletion text say it.
**Outcome**: asked 2026-12-22 (D69), answer: "Erase when it reconnects" (A)
**Flagged**: `revisit-security`, cleared 2026-12-22, `_docs/05_security/security_report_loop14_lent_computers.md`

### D4: who adds a storage machine
**Needs attention because**: authorisation.

| | A: any person the owner registered, on their own page; the admin sees and removes all | B: the admin only |
|---|---|---|
| Reversible | yes | yes |
| If it is wrong | leak of encrypted bytes, ids and sizes to a member | nothing |
| Standard | devices are added by their owner today | data servers are added by the admin today |
| Critical resource | none named | none named |
| Automation | by itself | manual: the owner adds every machine |

**Second opinion** (independent agent, Opus, 2026-12-22): the same option, with a per-person permission: on for invited people, off for sign-ups until
an admin allows it (accounts do not record how a person joined; the invite row can vanish with its admin): agrees. The D1 check, asked about
something else, preferred B because sign-up is open to strangers; the permission answers that.
**Recommendation**: A with the permission, decided by automation.
**Outcome**: asked 2026-12-22 (D70), answer: "Each registered person" (A with the permission)
**Flagged**: `revisit-security`, cleared 2026-12-22, `_docs/05_security/security_report_loop14_lent_computers.md`
