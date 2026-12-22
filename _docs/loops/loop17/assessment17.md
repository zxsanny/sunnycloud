# Feature assessment — loop 17

loop: 17
feature: multiple-shared-vaults
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | A second vault, each with its own passphrase | covered | `service_root.rs`, `vault.several.test.ts`, smoke 1 and 3 |
| S2 | The list, own and shared, one in the trash marked | covered | `vault.several.test.ts`, `vault.ui.spec.ts`, smoke 2 and 5 |
| S3 | An address per vault; the old address and a folder's id still work | covered | `routes.test.ts`, `vault.ui.spec.ts`, smoke 1 and 9 |
| S4 | Share one vault, the other stays private | covered | `service_shared.rs`, `shared_vault.rs`, smoke 4 to 6 |
| S5 | The person goes to another vault while something runs | covered | `vault.several.test.ts` |
| S6 | A vault from another computer; a swapped or older vault | covered; an unknown one opens without a question (owner, V4) | `vault.several.test.ts`, smoke 7 and 8 |
| S7 | A browser that remembers its one vault from before | covered | `vault.several.test.ts` |
| S8 | Moving files from one vault to another | out of scope: refused, each has its own key | `vault_moves.rs` |
| S9 | Several vaults on the phone | out of scope | backlog `phone-list-of-vaults.md` |
