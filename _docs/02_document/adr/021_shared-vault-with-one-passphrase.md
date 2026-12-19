# ADR-021: A vault is shared in place with other users, who open it with the owner's passphrase

- **Status**: Accepted
- **Date**: 2026-12-19
- **Deciders**: the project owner
- **Amends**: ADR-007 ("a vault has a single owner": it still has one owner, who may now share it), ADR-020 (a vault root may be shared; nothing inside a vault may be shared on its own)
- **Superseded by**: —

## Context

An account has one end-to-end encrypted vault, opened with a passphrase or a 256-bit recovery key that wrap a random vault key in a
557-byte header (`contracts/19_vault_core/vault_format.md`). Sharing it is refused everywhere: user shares refuse a vault node
(`src/components/06_sharing/src/members.rs:56-60`), the shared-folder reach query closes at any vault node
(`src/components/02_tree/src/shared_repo.rs:17-21`), and the web loads only the account's own vault
(`src/web/src/lib/vault/vault.svelte.ts:46-62`). The owner asked on 2026-12-19 to move data to other accounts and then to build
shared vaults now, before team spaces.

Every file key is wrapped by the one vault key (`vault_format.md`, wrapped file key), so whoever can open the vault can open every
file in it, and the vault key cannot change without rewriting every revision.

## Decision

The owner shares the **vault root** with another user through the existing `node_shares` table (ADR-020), as view or edit. The
member opens it with **the owner's passphrase or recovery key**, which the owner tells them outside the app. The vault format, the
header and the vault core do not change.

- Only the vault root can be shared. A node inside a vault is refused as a share target, because any part of a vault hands over the
  whole key.
- The server serves the owner's header to a member through the received-share prefix (`/api/v1/received-shares/{share_id}/vault`)
  and the member's file requests through the routes ADR-020 already has. Writing the header (passphrase change, new recovery key)
  stays with the owner.
- View: list, download, decrypt names. Edit: also upload encrypted revisions, create folders, rename and move inside the vault,
  delete. A move across the vault boundary stays refused (409 `vault_boundary`).
- Ending a share stops the server from serving that person at once. The web tells the owner that a removed person still knows the
  passphrase and may have kept what they opened, and offers a passphrase change.
- A browser remembers each vault it has opened by vault id (the D53 record), so a member's own vault and a shared one do not refuse
  each other.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| Each member unlocks with their own passphrase (a one-time member key, then a member wrap stored per share; independent second opinion's proposal) | New vault crypto and a new wrap format for the outside review, about 20 to 30 points; the owner chose the smaller design (2026-12-19). Can be added later beside this one: a member wrap is an extra row, not a header change. |
| Public-key wraps per member (X-Wing) | No per-person key infrastructure exists; the server could swap a member's public key unless people compare fingerprints. |
| Vaults in team spaces (ADR-018) | Team spaces are superseded by in-place sharing (ADR-020) and not built; AZ-4485 refuses vaults in spaces. |

## Consequences

### Positive

- No change to the vault format or the vault core; the outside review scope grows only by the server and web access rules.
- Members see the files in place; nothing is copied.

### Negative

- Everyone who uses the vault knows the same passphrase. A change of passphrase must be told to every member again.
- A removed member may keep the passphrase and anything they opened; the vault key cannot be rotated without a new vault.
- The vault is only as safe as the most careless person who knows the passphrase.
- Row-level security does not protect the owner's other files from a member; the check in 02 is the only barrier (as ADR-020).

### Neutral / Open

- Members' unlock failures are audited on the owner's vault, with the member as actor.

## Evidence

- Owner answers 2026-12-19 in the session: "Build shared vaults now", then "One shared passphrase" over "Own passphrase each".
- Independent second opinion (2026-12-19): per-member wraps through `node_shares`, rejected by the owner for size.
