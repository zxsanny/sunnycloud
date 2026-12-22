# ADR-023: Members' computers keep encrypted second copies

- **Status**: Accepted (2026-12-22, the owner: "that's a nice feature … implement it")
- **Date**: 2026-12-22
- **Deciders**: the project owner
- **Supersedes**: — (amends ADR-019: a second kind of machine beside the data server)
- **Superseded by**: —

## Context

A data server (ADR-019) keeps everything, holds the master key and can take over, so it can only be a machine the owner trusts fully. Family members have computers with free disks. The owner wants those disks to belong to the one shared space of the team. A member's computer must not be able to read other people's files.

- Acceptance criteria touched: AC-27 (account deletion), AC-43 (envelope encryption), AC-73, AC-80
- Decisions: D66 to D70 in `_docs/02_task_plans/storage-machines-of-members/decisions.md`

## Decision

We add a machine kind of its own, the **lent computer** (in code: storage machine). It runs the same release as `sunnycloud storage-machine run`, dials the main server, and keeps stored files exactly as they lie there: encrypted, named by a random id. It gets no key, no name, no account and no database row.

- **Who.** Invited people may add a computer, others after an administrator allows it. The owner or an administrator removes it. Joining is a one-time code exchanged for the computer's own token, a separate token kind.
- **Where copies go.** Two people's computers per file, those with the most room first. The main server keeps the record of every copy from before the first byte leaves until the computer says it is erased.
- **What counts.** Only a copy that is proven: the computer answers a random question about the whole file, and the main server compares with the answer from its own checked file. Asked again every 30 days; no answer means "not known", never "damaged".
- **Erasing.** Only on the main server's order: 30 days after a file is gone, at once for a deleted account or a removed computer. A mass deletion stops erasing until an administrator releases it. A refusal or silence never erases anything.

- **Repair.** When the main server's own file is damaged or lost, it asks a computer with a proven copy to send it back, and installs it only after its own check against the record.

**Amended 2026-12-22 (loop 18, D71, D72, AZ-4746): files may leave the main disk.** When it runs full, large files older than 30 days leave it and lie only on lent computers, always with two people. That is what makes all disks one shared space.

- A file leaves only after both computers answered a question asked for that move and handed out random pieces of it. The main server marks it (`blobs.moved_out_at`) in the transaction that proves this, and deletes its file afterwards.
- Such a file opens straight away: the lent computer keeps one outgoing connection, the server reads ranges over it and verifies every chunk before releasing it. Nobody needs to open a port at home.
- With fewer than two good copies the file comes back to the main disk. A removed computer, a deleted owner's computer and a lowered limit give files back before they erase.

## Alternatives considered

| Alternative | Why not |
|---|---|
| A data server on the member's computer | it holds the master key: its owner could read everything |
| A data server without a key, as a switch of the same kind | the takeover, database and key rules of ADR-019 would all need a second meaning |
| Trusting the computer's word that it has a copy | a full disk or a dishonest owner would be noticed only when the copy is needed |
| BitTorrent or another peer protocol | members' computers would need to reach each other; the project's own link already exists |

## Consequences

- A member who takes a disk away or never comes back keeps bytes nobody can read. We can ask for erasing, not force it; AC-27, the privacy page and the deletion text say so.
- The main server reads each file once per question. Open questions per computer are bounded by count and bytes.
- A lent computer learns the number, sizes and arrival times of files.
- A backup of the main server no longer holds files that left it. Losing both computers of a file within the same week loses the file. The owner accepted two copies (D66).
- The server's own full-copy data server does not stop files from leaving (D72); it keeps what fits.
- Opening such a file is as fast as the upload speed of the lent computer, and impossible while both are off.
- The join route is public. It gives one answer for every refusal and is rate limited.

`revisit-security`: other people's encrypted files leave the server, and a new public route and token kind exist. Security audit of loop 14.
