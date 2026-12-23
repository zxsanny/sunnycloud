# ADR-024: An account has several vaults, each with its own address

- **Status**: Accepted
- **Date**: 2026-12-22
- **Deciders**: the project owner
- **Amends**: ADR-007 (one vault per account), ADR-021 (which vault is shared)
- **Superseded by**: —

## Context

An account had one vault (owner, 2026-11-11). Since ADR-021 a vault can be shared, and everybody who opens it knows its one
passphrase. With one vault a person has to choose: keep private files in it, or share it. The owner asked on 2026-12-22 for several
vaults, each created and shared on its own, with the list at `/vaults` and every vault at an address with its own id.

## Decision

- The unique key on `vaults.account_id` goes. One vault per folder (`root_node_id`) stays. There is no limit on their number.
- `GET /api/v1/vaults` has all of them, oldest first. An app that knows of one vault takes the first, which
  stays the same until that vault is erased for good.
- Sharing does not change: a share names one vault's root folder, and the reach of a share is one vault (ADR-021).
- The web shows `/vaults`, `/vaults/{vault id}` and `/vaults/{vault id}/{folder id}`. One vault is open at a time: going to another
  one, or to the list, ends the worker that holds the keys.
- A browser remembers each vault on its own (`vault_core_api.md`, What a device remembers). The server's id says which record to try
  first and is never trusted alone.
- A vault that is new to a browser which knows others opens without a question (owner, 2026-12-22). A vault that the browser has
  opened before is still refused when it was swapped or is older.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| Remember a vault by the server's id only | A hostile or restored server offers an old header under a new id, and an old passphrase opens it without a word. |
| Ask once about a vault new to this browser | The owner preferred no extra step (`multiple-shared-vaults/decisions.md` V4). |
| Several vaults open at once | More keys in memory and more to lock; nobody asked for it. |
| A field in the vault header that says "one of several" | Changes the reviewed vault format; the vaults in use have the old header. |

## Consequences

### Positive

- Private and shared vaults are apart, each with a passphrase of its own.
- No change to the vault format, the vault core or the sharing rules.

### Negative

- A person can give two vaults the same passphrase; sharing one then gives away the other's. The form says so, nothing prevents it.
- A made-up vault under a new id is not noticed. The same holds for a browser from the time with one vault until it has opened that
  vault once more: its record does not say which server id it belongs to.
- A phone app from before 2026-12-23 shows the oldest vault only. When that vault is erased for good, it meets the next one and says
  that the vault was changed; the person has to confirm it there. Since AZ-4783 the app has the list and a record for each vault.
- The migration goes back only while no account has more than one vault.
