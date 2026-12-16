# A vault folder refuses entries that are not encrypted [v1.2]

**Task**: AZ-4662_vault_refuses_plain_entries
**Name**: Vault refuses plain entries
**Description**: Under a vault root the server refuses a new file, revision, folder or name that does not have the form of a vault entry, so that the ordinary file page, a synced folder or an older client cannot put readable files into the vault
**Complexity**: 3 points
**Dependencies**: AZ-3927_vault_membership_wiring, AZ-4659_vault_encrypted_names, AZ-4011_file_encryption_stream
**Component**: 02 tree, 03 transfer [v1.2]
**Tracker**: AZ-4662
**Epic**: AZ-3648 (E-30)

## Problem

A move into a vault is refused, because it would put a readable file there (20 `description.md` section 10, 5b). An upload
or a new folder does the same and is not refused: 03 passes `client_meta` through without looking
(`src/components/03_transfer/src/commit.rs:117`), and 02 only copies `vault_id` from the parent. No answer tells a client
that a folder belongs to a vault, so the file page and the desktop app treat it like any other folder.

## Outcome

- Under a vault root the server refuses: a file or revision whose `client_meta` has no `vault_envelope` string of the form
  in `vault_format.md`; a new file, folder or new name that is not a sealed name.
- It checks the form only. It has no key, and a client that writes a false form harms only its own vault.
- Names the server makes itself (conflict copy, restore) pass: a sealed name followed by the server's suffix.
- One typed refusal, the same for a single commit, a batch entry, a new folder and a rename; a batch refuses that entry only.

## Acceptance Criteria

**AC-1: A plain file is refused**
Given a vault folder
When a file is committed into it without `vault_envelope`, with a malformed one, or under a plain name
Then that entry is refused, no node or revision is made, and the other entries of the batch are committed

**AC-2: A plain folder or new name is refused**
Given a vault folder
When a folder with a plain name is created in it, or an entry is renamed to a plain name
Then the request is refused and nothing changes

**AC-3: Sealed entries work as before**
Given a sealed name and a valid envelope
When they are committed, put into conflict, restored and moved inside the vault
Then every step succeeds

**AC-4: Nothing changes outside a vault**
Given a folder outside every vault, and the vault root itself
When a file is uploaded with or without `client_meta`, or the vault root is renamed
Then the answers are those of today

## Constraints

- The form check is a few lines in one place; no dependency of the server on `vault-core`.
- The refusal code goes into `error_codes.md`, `vault_http_api.md` and the OpenAPI document of vault builds, and the web and
  desktop apps map it to a message (no retry).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The form of a sealed name | Owner, D54 | decided 2026-12-16 (option A): 216 base64url characters, `vault_format.md` | Medium |
| The desktop app shows the vault folder as folders with unreadable names; leaving it out of the sync may be better | to assess with AZ-3954 | open | Low |
