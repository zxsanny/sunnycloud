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

## Stored values

Codes `sc_smj_…`, tokens `sc_smt_…`; the database holds their SHA-256 only (`storage_machines`,
`storage_lending_permissions`, the first in system scope only, the second also in its own account's).
