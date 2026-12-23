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
D66 in `_docs/02_task_plans/vault-long-names/decisions.md`: open.
