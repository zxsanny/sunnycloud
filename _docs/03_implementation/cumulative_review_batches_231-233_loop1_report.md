# Cumulative Review: batches 231 to 233 (loop 1)

**Date**: 2026-12-15
**Range**: `1ec3c56..` the commit of batch 233 (vault files, vault size limit, vault list route, locking and wiping)
**Verdict**: PASS_WITH_WARNINGS

What the batches do to each other and to the architecture. Each batch had its own review (`batch_231`, `batch_232`,
`batch_233`).

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| C1 | Low | Docs | `contracts/20_vault_service/vault_http_api.md` | The list route cited D53 as decided; the owner has not answered it | fixed |
| C2 | Low | Docs | batch 231, finding 4; `vault_core_api.md` Open point 11 | Recorded as a limit of the cipher library; it was a leak that the crate can close | fixed in batch 233 |

## Cross-batch checks

| Check | Result |
|---|---|
| The same rule in two places | The server (03) repeats two numbers of the file format, 16 bytes per chunk and 64 KiB as the smallest chunk. On purpose: no server component links `vault-core`. Both places name `vault_format.md`, where a change needs a new format version |
| Size limit on both sides | The client refuses above 104,857,600 bytes of the file, the server above 104,883,200 encrypted bytes. Every file the client accepts passes the server, at every chunk size |
| Wiping (batch 233) and file encryption (batch 231) | The known file and header still match byte for byte, so the rewrite of the key handling changed no format |
| Layers | `scripts/ci/layering.py`: 19 of 19 rules hold, with one new exact version (`poly1305`) |
| Vault routes and credentials | All five vault routes refuse device tokens. This fits the scope: the desktop app has no vault access in v1.2 |

## Carried forward

- Owner decisions D53 (what a device remembers of its vault) and D54 (how long a file name in the vault can be). They block
  AZ-4013, AZ-4014, AZ-4659 and AZ-4662.
- The server still accepts plain files into a vault folder (AZ-4662).
- From batches 207-227: F11, F12, F16, F17 are still open there.
