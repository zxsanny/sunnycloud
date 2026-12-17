# Cumulative Review: batches 234 to 236 (loop 2)

**Date**: 2026-12-16
**Range**: `a9cfd8e..` the commit of batch 236: encrypted names, the interfaces for the browser and the phones, the server's rule for
vault entries, the vectors, the damaged inputs
**Verdict**: PASS

## Checks

| Check | Result |
|-------|--------|
| File length, 500 lines | `02_tree/src/publish.rs` had 508: fixed in batch 236. Lockfiles and the generated API types are exempt |
| Swallowed errors (`let _ =`, `.ok();`, `.unwrap()`, empty `catch`, `2>/dev/null`) in added lines | none |
| Layering | `scripts/ci/layering.py`: `vault-core` is linked by no release build; the server does not depend on it |
| The same number in two places | The length of an encrypted name (216) is in `vault-core` and in `sc_names`; the name tests of the core check `is_sealed_name` on every name it seals. The length of an envelope (160) is in `vault-core` and in `02_tree/src/vault_form.rs`; the first test of the real core against the real server comes with AZ-3928 |
| Error lists | `vault_entry_not_encrypted` is in the code table, the API document, the generated web client, the three places of the web app that can receive it, and the desktop's outcome table |

## Read across the batches

- **One place per concern.** Names, files and headers of the core share `secret.rs` (seal, open, keyed hash, wiping). The browser
  and the phones share `session.rs`. The server's form rule is one file.
- **What a device keeps** (batch 235) and **the vectors** (batch 236) agree: the record is made of fields of the header, and the
  vector file holds the header before and after a change of the passphrase, so the counter and the seal are fixed there too.
- **Nothing ships early.** No page, no phone build and no release of the server links the core; the vault routes exist only with
  the server's `vault` feature. The check of readable entries is in every build and does nothing without a vault.

## Carried forward

- The external review (AT-19-2) is not booked. v1.2 cannot ship without it.
- The Swift bindings and Safari have never run (`NOT-RUN(H-MAC)`).
- The desktop app shows a vault folder as folders with unreadable names: to decide with AZ-3954.
