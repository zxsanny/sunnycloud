# The vault file limit allows for the encryption overhead: a 100 MiB file is accepted [v1.2]

**Task**: AZ-4660_vault_limit_overhead
**Name**: Vault limit overhead
**Description**: The server compares the encrypted size of a vault file with exactly `max_vault_file_bytes`, so a file of exactly 100 MiB is refused; let the server's check allow for the 16 bytes that encryption adds per chunk
**Complexity**: 1 point
**Dependencies**: AZ-3927_vault_membership_wiring
**Component**: 20 vault_service [v1.2] (the change lands in 03)
**Tracker**: AZ-4660
**Epic**: AZ-3648 (E-30)

## Problem

`within_vault_limit` (`src/components/03_transfer/src/vault_limit.rs`) gets the size of the ciphertext: the plaintext plus
16 bytes per chunk (`vault_format.md`, Chunk stream). At 1 MiB chunks a 100 MiB file is 104,859,200 bytes and is refused,
against AC-14, AZ-3954 AC-4 and AZ-4026 AC-4. The server cannot see the chunk size, so it allows for the smallest one.

## Outcome

- The server accepts up to `max + 16 * ceil(max / 64 KiB)` bytes for a file in a vault (104,883,200 at the default).
- The exact limit on the plaintext stays with the client (`begin_encrypt`, `TooLarge{limit}`).
- `upload_service.md` and 20 `description.md` section 6 say so.

## Acceptance Criteria

**AC-1: A file at the limit is accepted**
Given the default limit and the encrypted sizes of a 100 MiB file at 64 KiB, 1 MiB and 4 MiB chunks
When they are declared at upload start, and published by a commit and by a batch
Then all are accepted

**AC-2: One byte more is refused**
Given one byte above the largest of these sizes
When it is declared or published
Then it is refused with `vault_file_too_large`

**AC-3: Outside a vault nothing changes**
Given the same sizes for a file outside a vault
When they are uploaded
Then the vault limit does not apply
