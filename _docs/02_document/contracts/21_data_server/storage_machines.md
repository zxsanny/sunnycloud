# Contract: computers of family members that lend disk space

Component 21, main server role. Rust: `src/contracts/src/storage_machine/`. Decisions: D67 to D70
(`_docs/02_task_plans/storage-machines-of-members/decisions.md`). Tasks AZ-4739 to AZ-4745.

A lent computer ("storage machine") keeps encrypted copies. It is not a data server: it holds no master key, no database
and no replication login, and neither kind accepts the other's code or token.

## `StorageLending`

| Call | Caller | Rule |
|---|---|---|
| `add(person, name)` | session of a person who may lend | returns the join code once (15 minutes, single use); at most 20 computers per person |
| `join(code)` | public | the computer's token, once; unknown, used, expired, other kinds' codes and an inactive owner are one `JoinRefused`, counted in `storage_machine_join_refusals_total` |
| `own(person)`, `remove_own(person, id)` | session | own computers only; another person's id is `NotFound` |
| `all`, `remove`, `allowed`, `allow` | administrator session or operator | every computer; who may lend |
| `pool` | administrator session or operator | what lent computers add to the shared space, and the files that lie only there |

Who may lend: invited people and the first administrator from the start; a person who signed up without an invite after an
administrator allows it. Taking the permission away stops new computers only.

States: `waiting_for_join`, `joined`, `removed`. A waiting computer that is removed is deleted. A joined one keeps its row
and its token hash, also after its owner's account is gone.

## `StorageMachineAuthenticator`

| Presented token | Answer |
|---|---|
| joined, owner active, joined under the database epoch in force | let in |
| removed | let in with `removed: true`: the only thing it may get is the order to erase everything |
| owner disabled or being deleted, joined before a restore, unknown, any other credential | `Forbidden` |

`Forbidden` never means "erase": the program keeps its copies and tries again.

## `LentCopies`

The computer always starts the exchange. The main server holds the books (`storage_copies`); the computer only reports.

| Call | Rule |
|---|---|
| `work(machine, space)` | keeps the space report (limit, used, free) and returns what to erase, fetch, prove and offer; a removed computer gets `EraseEverything`, or first the moved files it must give back. Each list repeats until the computer reports it done |
| `open(machine, blob, range)` | stored (encrypted) bytes of a file assigned to this computer, one range of at most 64 MiB. The hand-out is recorded first and takes back what the computer had proven about the file |
| `held(machine, files)` | files the computer holds whole; one the server never gave it is taken into the books, so it is used or erased |
| `lost(machine, blobs)` | damaged or missing there; fetched again |
| `answer(machine, answers)` | answers to questions; the reply never says whether they were right |
| `erased(machine, blobs)` | strikes off copies that were ordered erased, and no others |
| `erased_everything(machine)` | removed computers only; its token is unknown from then on |

A report has at most 1000 entries.

**A copy counts only when proven.** A question is a random 32-byte key; the answer is HMAC-SHA-256 under it over the whole
stored file. The main server works out the same from its own copy (`StoredAnswers`, 04) and compares. An answer can be
given only by who reads the whole file after the question was asked. A file the main server itself finds damaged fails
nobody's answer. A question not answered within 24 hours ends the earlier proof: the copy stays on record, does not count,
and is asked about again.

## `LentEraseStop`

Files deleted in the ordinary way keep their lent copies for 30 days. After a mass deletion erasing stops until an
administrator releases it (D69). Deleted accounts and removed computers never wait for a release.

## HTTP (AZ-4742)

| Route | Class | Port |
|---|---|---|
| `POST /api/v1/storage-machine-joins` | Public | `join` |
| `POST /api/v1/storage-machine/work-orders` | StorageMachine, removed too | `work` |
| `GET /api/v1/storage-machine/stored-blobs/{blob_id}` | StorageMachine | `open`; a closed `Range` is mandatory, else 416 |
| `POST /api/v1/storage-machine/lost-copies` | StorageMachine, removed too | `lost` |
| `POST /api/v1/storage-machine/held-copies`, `erased-copies`, `answers` | StorageMachine | `held`, `erased`, `answer` |
| `PUT /api/v1/storage-machine/repair-offers/{blob_id}/pieces/{offset}?stored_len=N` | StorageMachine, removed too | `RepairIntake::offer_piece` |
| `POST /api/v1/storage-machine/full-erasures` | StorageMachine, removed too | `erased_everything` |
| `POST`, `GET /api/v1/storage-machines`, `DELETE /api/v1/storage-machines/{id}` | SessionOnly | `add`, `own`, `remove_own` |
| `GET /api/v1/storage-machine/reading-channel` | StorageMachine, removed too | `LentChannels::open`, a WebSocket (below) |
| `GET /api/v1/admin/storage-machines`, `DELETE /api/v1/admin/storage-machines/{id}` | Admin | `all` with `allowed`, `stopped_at` and `pool`; `remove` |
| `PUT /api/v1/admin/users/{id}/storage-lending` | Admin | `allow` |
| `POST /api/v1/admin/storage-erase-releases` | Admin | `release` |

Every refused credential, and a removed computer on any other route, gets one and the same 403 `forbidden`.

## Repair (AZ-4744)

A file the main server marked damaged or missing, or a moved file it wants back, is listed under `offer` for every computer
that holds a copy, removed ones too, the smallest first, at most 10 at a contact (one that does not fit yet never holds up one that does). An unproven copy is asked for as well,
because after a restore of an older database nobody has proven anything; every byte is checked on arrival (AZ-4747). The computer checks its copy and sends it in pieces of 4 MiB through the same intake as a data server's
repair (`contracts/21_data_server/ports.md`, `MainRepairIntake::for_lent`).

| Rule | How |
|---|---|
| Only the right bytes are installed | 04 checks the complete candidate against the main server's own record |
| Less trust than a data server | the right to offer and the stated length are checked on every piece, before a byte is kept |
| A rejected copy no longer counts | it is taken as lost, so this computer is not asked for it again before it holds a new one |
| Only what fits is taken | before the first piece the main disk must have room for the file twice above its floor (staged, then installed); without it the answer is `not eligible`, the computer keeps its copy and is asked again. The space limit does not count here |
| Nobody holds back another | staging and receiving are per computer; only the final decision runs one at a time |

## Moved files (AZ-4746, AZ-4747)

A file with `blobs.moved_out_at` is no longer on the main server's disk; its copies on lent computers are the file. A copy is
*good* when it is proven (within 30 days), not ordered erased and not `leaving`, on a computer in service that was heard from
within 7 days and whose owner is active.

| Rule | How |
|---|---|
| Never handed out, asked about or copied again while away | the main server has no bytes to give or compare |
| Two people hold a good copy, or it comes back | with fewer, the file is in `storage_returns`: every holder is asked to offer it, and once installed it is an ordinary file |
| A removed computer gives back first | it gets only `offer` until no moved file needs it, then the order to erase everything; the same when its owner's account is deleted |
| A lowered limit never erases it | the copy is marked `leaving`: it stops counting, so the file comes back, and only then is it erased |
| The same for a file that is damaged or absent | before a removed computer erases, and before a limit takes a copy, the main server looks whether it really has those files. One it only believes to have (an older database was restored, a disk was replaced) is marked unavailable and asked back |
| Nobody can fetch a file that is being proven | no hand-out while the file is about to leave, or while any computer of the same owner has an open question about it; otherwise one computer could answer for another |
| A deleted account or file is erased as always | no waiting: the file itself is gone |

### Leaving the main disk (AZ-4750)

Once a minute, while less than 15% of the main disk's usable room is free, files are chosen until as much is under way as
brings it to 20%: the largest first, older than 30 days, no previews, each with good copies of two people on computers that can be read now. A row in
`storage_moves` lasts 24 hours. In that order:

1. Every holder is asked a new question that carries the move's id. An answer to any other question does not count for it.
2. When computers of two people answered rightly, eight random chunks are read from each over its reading connection.
3. One transaction locks the owners, the computers, the file and its copies, checks every condition of a good copy again (heard from within 10 minutes) and
   sets `blobs.moved_out_at`.
4. After the commit the main server's file is deleted. When that fails, or the server stops first, the mark is taken back and the
   file stays.

Eight random chunks of each copy of a moved file are read every week; right ones renew the proof, wrong or absent ones end it.
The computers take turns, and one that needs more than 15 seconds for a check counts as not readable, so a slow computer never
holds up the others, nor the wish to bring files back, which comes first.

### The reading connection (AZ-4748)

The route is a WebSocket, so every front door must pass its upgrade over HTTP/1.1 (the matcher in the three Caddyfiles).

The program keeps one WebSocket open to `reading-channel`, and opens it again after a cut. Binary frames, big-endian.

| Frame | Layout |
|---|---|
| request, server to computer | id u32, blob id 16 bytes, offset u64, length u32 (1 byte to 4 MiB) |
| answer, computer to server | id u32, kind u8: 0 and up to 64 KiB of the range in order, or 1 "not held" |

At most 8 requests are open per computer. A read that gets nothing for 10 seconds, or arrives slower than
64 KiB a second, fails; a computer that was silent all that time
is disconnected. A frame that answers nothing asked ends the connection. A newer connection of the same computer replaces the older.
The bytes are what the computer says they are: 04 opens every chunk with the file's key before one byte is released, asks the next
holder when a chunk does not verify, and ends that copy's proof. At most 64 reads wait for lent computers at the same time, so they
never take all threads that read files.

### Shared space (AZ-4751)

`free = main room + max(0, min(sum/2, sum - largest) - moved bytes)`, over the bytes each person's computers take in all (the
limit, or used plus free when less). A computer counts when it was heard from in at least 9 of 10 full hours of the last week, or of
its life when younger, which is a day at least (`storage_machine_hours`). Uploads are admitted by the main disk alone.

## The program (AZ-4743)

`sunnycloud storage-machine run`, component 21 `lender/`, on Linux. No key and no database. One pass: report files in place
(once after a start), ask for work, erase, bring back, prove, fetch; again at once after work, else after 60 s.

| Rule | How |
|---|---|
| Erases only on an order | a refusal, an error or an unusable answer erases nothing |
| A cut transfer goes on | the bytes that arrived stay in `parts/`; the next fetch asks for the rest |
| A file counts as held only whole | read back for its SHA-256 and synced before it is put in place |
| Never past the limit or into the kept free space | checked before each file |
| Damage is noticed | every answer and a slow round of its own (1 MiB/s) compare the file with its checksum; a damaged one is reported and fetched again |
| An unmounted disk is not filled | the token lives in the lent folder, so without the disk there is no token |

Install package and guide: `deploy/storage-machine/`, `_docs/04_deploy/lend_disk_space.md`.

## Stored values

Codes `sc_smj_…`, tokens `sc_smt_…`; the database holds their SHA-256 only (`storage_machines`,
`storage_lending_permissions`, the first in system scope only, the second also in its own account's). The books of copies,
questions and the erase stop are in system scope only.
