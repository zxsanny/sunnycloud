# Security audit — loop 31, long vault names and the steady upload panel (AZ-4778, AZ-4779)

**Date**: 2026-12-23
**Scope**: `git diff origin/dev..loop/31-vault-upload-progress -- src` (vault format, names, tree, transfer, migration, web, phone core); read by an independent reviewer as well
**Verdict**: PASS after one fix; no open finding

| Area | Result |
|------|--------|
| Paths in a zip (zip slip) | **Found and fixed (High)**: a name was made safe first and cut to 255 bytes after, so an editor of a shared vault could seal `..` and 254 spaces and get an entry `../`. `savedName` now makes the result safe after the cut (`zip.test.ts`) |
| Cryptography | Version 2 of a sealed name has its own key and cipher contexts, a random 24-byte nonce, and binds kind and vault as version 1 does. An independent implementation gives the same bytes. Version 1 is only opened, never written |
| Downgrade and altered names | The version must be the one of the stored length; altered, cut and foreign names are refused with a typed error, no panic found |
| What the server learns | Less than before: every new name has one length, so the length of a name is hidden up to 256 letters |
| Plaintext in memory | Names and padding are in wiped buffers (`tests/wiping.rs`). The Unicode library's own buffer may leave the stack for a very long run of accents; accepted |
| Input checks | The long form is refused outside a vault and for the vault's own folder (folder, rename, batch, upload start); the database has the same limit as a second line |
| Resource use | A name grows from 216 to 1,444 bytes; keys stay below the index row limit, a full batch far below the 4 MiB body limit |
| Migration | Adds and widens checks only; a short exclusive lock on `nodes`. The way back refuses while long names exist |
| Access control, dependencies, edge config, logging | Unchanged |
