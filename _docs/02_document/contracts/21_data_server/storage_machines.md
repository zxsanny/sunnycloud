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
| `work(machine, space)` | keeps the space report (limit, used, free) and returns what to erase, fetch, prove and offer; a removed computer gets `EraseEverything` only. Each list repeats until the computer reports it done |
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
| `POST /api/v1/storage-machine/held-copies`, `lost-copies`, `erased-copies`, `answers` | StorageMachine | `held`, `lost`, `erased`, `answer` |
| `PUT /api/v1/storage-machine/repair-offers/{blob_id}/pieces/{offset}?stored_len=N` | StorageMachine | `RepairIntake::offer_piece` |
| `POST /api/v1/storage-machine/full-erasures` | StorageMachine, removed too | `erased_everything` |
| `POST`, `GET /api/v1/storage-machines`, `DELETE /api/v1/storage-machines/{id}` | SessionOnly | `add`, `own`, `remove_own` |
| `GET /api/v1/admin/storage-machines`, `DELETE /api/v1/admin/storage-machines/{id}` | Admin | `all` with `allowed` and `stopped_at`; `remove` |
| `PUT /api/v1/admin/users/{id}/storage-lending` | Admin | `allow` |
| `POST /api/v1/admin/storage-erase-releases` | Admin | `release` |

Every refused credential, and a removed computer on any other route, gets one and the same 403 `forbidden`.

## Repair (AZ-4744)

A file the main server marked damaged or missing is listed under `offer` for every computer in service with a proven copy, at
most 10 at a contact. The computer checks its copy and sends it in pieces of 4 MiB through the same intake as a data server's
repair (`contracts/21_data_server/ports.md`, `MainRepairIntake::for_lent`).

| Rule | How |
|---|---|
| Only the right bytes are installed | 04 checks the complete candidate against the main server's own record |
| Less trust than a data server | the right to offer and the stated length are checked on every piece, before a byte is kept |
| A rejected copy no longer counts | it loses its proof, so this computer is not asked for it again before it proved a new one |
| Nobody holds back another | staging and receiving are per computer; only the final decision runs one at a time |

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
