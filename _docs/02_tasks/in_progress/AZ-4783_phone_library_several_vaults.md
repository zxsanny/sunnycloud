---
loop: 32
branch: dev
---
# Phone library: several vaults, and vaults shared with the person

**Task**: AZ-4783_phone_library_several_vaults
**Complexity**: 5 points
**Dependencies**: AZ-4754, AZ-4712, AZ-4026
**Component**: 17 android_app (`mobile_vault`), 13 sync_core
**Tracker**: AZ-4783
**Epic**: AZ-3637

## Problem
The web has several vaults per person (ADR-024) and vaults that others share (ADR-021). `PhoneVault` takes the first entry of the
list and keeps one record per account: a second vault cannot be reached, and when the oldest one is erased for good the next one is
called a changed vault.

## Design
- `HttpSyncClient::within_share(share)`: the same client (sign-in, limits, cancel), its file requests under
  `/api/v1/received-shares/{share}`. One place adds the prefix, as `src/web/src/lib/api/tree.ts` does.
- `state()` lists the vaults while none is open; the calls that open one take an entry of that list.
- Records follow `vault_core_api.md`, What a device remembers. Rules are those of `src/web/src/lib/vault/known.ts`.

## Acceptance Criteria
| # | Given / When / Then | Test |
|---|---------------------|------|
| AC-1 | Two own vaults and a shared one / `state` / all three, own first, oldest first; the shared one with its owner and role | crate, pipeline |
| AC-2 | A person with a vault / `create` with another name / a second vault, both open with their own passphrase | crate, pipeline |
| AC-3 | The oldest vault is erased / the next is opened / no alarm | crate |
| AC-4 | A vault the phone knows is swapped, or its older header comes under a new id / `unlock` / `NotTheKnownVault`, passphrase not tried | crate |
| AC-5 | The record of the time with one vault / that vault is opened / it is found and moves to the vault's own record | crate |
| AC-6 | A shared vault with edit rights / list, add, save, rename, delete / works through the share; a wrong passphrase is reported there | crate, pipeline |
| AC-7 | A shared vault that may only be viewed / a change / `ReadOnly`, nothing sent | crate |
