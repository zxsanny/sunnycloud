# Encrypted file and folder names of the vault: `seal_name`, `open_name`, the file id in the name [v1.2]

**Task**: AZ-4659_vault_encrypted_names
**Name**: Vault encrypted names
**Description**: Fix the bytes of an encrypted file or folder name in `vault_format.md` and build `seal_name` and `open_name` in `vault-core`; the name of a file carries the file's id, so a client notices when the server swaps two files
**Complexity**: 3 points
**Dependencies**: AZ-4010_vault_create_unlock, AZ-4011_file_encryption_stream
**Component**: 19 vault_core [v1.2]
**Tracker**: AZ-4659
**Epic**: AZ-3645 (E-29)

## Problem

Names in a vault are ciphertext (owner, 2026-11-11, 20 `description.md` section 10), and the client takes the id it
expects a file to have from the encrypted name (owner decision D50, 2026-12-15). No task built either. Without it the
vault pages (AZ-3954, AZ-4026) would show plain names to the server, and a server that swaps two whole files would go
unnoticed (AC-60).

## Outcome

- The bytes of an encrypted name in `vault_format.md` (Open point 9): nonce, file id for files, name, tag, and a text
  form that survives the server's rules: NFC, full case folding, unique per folder, 255 bytes.
- `seal_name` and `open_name` in `vault-core`; `open_name` returns the name and, for a file, its `FileId`.
- The longest name a person can give is stated and checked before sealing.
- The server's conflict suffix never cuts a sealed name: `sanitise_label` (`src/shared/names/src/conflict.rs`) also replaces
  `.` by `_`, and `sc_names.md` promises that the first 216 bytes of a name without a dot survive every copy up to ` (999)`.
  Today a device label with a dot cuts it in a copy of a copy (D54, "Checked here").
- AC-42 says what holds in a vault: the server cannot compare the names, the apps do.

## Acceptance Criteria

**AC-1: Round trip through the server's name rules**
Given names in several scripts, at the length limit, and names that differ only in case
When they are sealed, pass the server's `validate_name` and `name_key`, and are opened
Then each gives back the same name and file id, two different sealed names never share a `name_key`, and sealing one name twice gives two different texts

**AC-2: A conflict copy made by the server stays readable**
Given a sealed name to which the server added its conflict suffix (`src/shared/names/src/conflict.rs`), at the longest allowed length too
When it is opened
Then the name and the id are those of the original, and the server's suffix is returned apart from the name

**AC-3: Altered and foreign names**
Given a sealed name with one changed character, a name of another vault, a file's name used for a folder and the other way round, and a plain name
When each is opened
Then each is refused with a typed error, and no error text carries a name

**AC-4: Too long**
Given a name one byte above the limit
When it is sealed
Then `TooLarge` with the limit is returned and nothing is sealed

## Constraints

- The bytes are a stored format and cryptography: the owner decides them from a card with an independent check
  (`design-decisions.md`), before the code.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The bytes and the text form of an encrypted name | Owner, before the code: D54 | decided: A (owner, 2026-12-16) | High |
| A shorter limit for names in a vault than outside it | Owner: D54 | decided: A, 104 bytes (owner, 2026-12-16) | Medium |
