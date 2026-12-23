---
loop: 32
branch: dev
---
# Android app: the Vault tab starts with a list of vaults

**Task**: AZ-4784_android_list_of_vaults
**Complexity**: 5 points
**Dependencies**: AZ-4783, AZ-4027
**Component**: 17 android_app (Kotlin channel, Flutter screens)
**Tracker**: AZ-4784
**Epic**: AZ-3637

## Design
Words and order are those of the web's Vaults page (`VaultsList.svelte`, `CreateVault.svelte`), approved with AZ-4754.
The list is shown whenever a person has a vault, also only one: from it a further vault is made. A lock stays on the page of the
vault that was open, so it is opened again without looking for it.

## Acceptance Criteria
| # | Given / When / Then | Test |
|---|---------------------|------|
| AC-1 | Own and shared vaults / the tab / "Your vaults", then "Shared with you" with owner and rights; no vault: the page as before | widget |
| AC-2 | The list / a vault is chosen / its name and the passphrase field; back leads to the list | widget, emulator |
| AC-3 | The list / New vault / a name is asked for (the first starts as "Vault"); a name in use is refused in plain words | widget, emulator |
| AC-4 | A vault that may only be viewed is open / its rows / no Add a file, Rename or Delete | widget |
| AC-5 | A vault in the Trash / the list / it says so and does not open | widget |
| AC-6 | An open vault locks by itself / the page of that vault, no name of a file | widget |

## Not here
Sharing a vault from the phone, restoring one from the Trash, leaving a share: on the web page. The iPhone app: `ios-vault.md`.
