# Phone app: a list of vaults

The web has several vaults per person since AZ-4754 (ADR-024). The Android app takes the first entry of `GET /api/v1/vaults`, the
oldest vault, and does not offer to make another one. It keeps working, but a person cannot reach a second vault on the phone.

Needed: a list of vaults with those shared with the person, a record per vault by the rules of `vault_core_api.md` (What a device
remembers), and creating a further vault. Contract: `phone_vault.md`. The iPhone app (`ios-vault.md`) starts with the list.

Until then: when the oldest vault is erased for good, the next one is first in the list and the phone calls it a changed vault
(`phone_vault.rs`, the check against the known record). The list ends that false alarm.
