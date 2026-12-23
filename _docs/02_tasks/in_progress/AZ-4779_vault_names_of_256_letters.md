---
loop: 31
branch: loop/31-vault-upload-progress
---
# A name in a vault can have 256 letters

**Task**: AZ-4779_vault_names_of_256_letters
**Complexity**: 5 points
**Dependencies**: AZ-4659, AZ-4662
**Component**: 19 vault_core, 02 tree, 03 transfer, helper 06, 16 web_app, mobile_vault
**Tracker**: AZ-4779
**Epic**: AZ-4473

## Problem
Owner, 2026-12-23: "enlarge name size - should be 256 letters". A vault name holds 104 bytes, about 52 Ukrainian letters (D54).

## Decision
D73 in `_docs/02_task_plans/vault-long-names/decisions.md`: every new name takes the larger form (owner, 2026-12-23).

## Scope
- `vault-core` seals a name of up to 256 characters into 1,444 characters and reads both versions.
- Server and database accept both forms in a vault and neither long form outside one.
- Web app and phone core give the new limit; the web app cuts a name longer than a disk takes when a file is saved, the extension kept. On the phone the system's own save dialog gets the whole name; Android's storage is expected to shorten it (not tried on a device).
- The desktop app leaves the long names out, as it does the short ones.
- Not included: the limit of 255 bytes for files outside a vault and for the vault's own folder.

## Acceptance Criteria
- AC-1: a name of 256 letters (Ukrainian, emoji, typed in pieces) is sealed, listed and opened again; 257 letters are refused with "up to 256 letters".
- AC-2: every new sealed name has 1,444 characters.
- AC-3: names sealed before this change still open, also as conflict copies.
- AC-4: the server refuses the long form outside a vault, for the vault's own folder too.
- AC-5: a conflict copy of a long name, and a copy of that copy, still opens.
- AC-6 (web app): a file with a name above 255 bytes is saved under a shorter name with its extension; two such names in one zip stay apart.
- AC-7: an independent implementation of the written format gives the same bytes.

## Release
The phone app that reads version 2 goes out before, or together with, the web app that writes it (D73).
