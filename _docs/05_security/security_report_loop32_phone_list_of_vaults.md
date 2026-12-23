# Security audit — loop 32, a list of vaults on the phone (AZ-4783, AZ-4784)

**Date**: 2026-12-23
**Scope**: the change of loop 32 in `src/mobile_vault`, `src/sync-core`, `src/mobile_backup`, the vault channel (Kotlin) and `src/mobile/lib`; read by an independent reviewer as well
**Verdict**: PASS after five fixes; no open finding above Low

| Area | Result |
|------|--------|
| A swapped or older vault | **Found and fixed (Medium)**: the record of an own vault was looked up by the id in the server's answer, so an answer with another id avoided the warning; now by the vault the person chose |
| Record of a known vault | **Found and fixed (Medium)**: a server that gave a new vault the id of a known one made the phone forget that one. A new vault now never replaces a record |
| The warning's words | **Found and fixed (Medium)**: "I made a new vault" was still offered as a reason to accept a changed vault. Only a restore of the server is one now, as on the web |
| Locked on the screen, open in memory | **Found and fixed (Medium)**: a late answer about an earlier vault, or a slow listing, could show the open vault as locked while its keys stayed in memory |
| Leaving while a vault opens | **Found and fixed (Medium)**: the vault still opened. The way back to the list now locks it |
| Own and shared vaults | Records are apart, per server address and account; neither refuses the other (tests) |
| Keys | One vault is open at a time; opening another wipes the keys of the one before. No key crosses to Dart |
| Names on the screen | A file of a locked vault that is still on its way is no longer named inside the next vault |
| Requests for a shared vault | All under the share's prefix; the token refresh keeps its own route and the sign-in, limits and cancel are shared |
| Rights | `ReadOnly` is refused on the phone before anything is sent; the server decides in any case |
| Logging, dependencies, server, edge | Unchanged; no name, passphrase, key or token in a log |

Known limits, unchanged (ADR-024): a made-up vault that the server lists under a new id is not noticed, and neither is one it shares anew.
Low, accepted: an editor made viewer while the vault is open still sees the buttons until the next lock; the server refuses each change.
