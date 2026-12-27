# Security audit — loop 46: zips, drag and drop, camcorder videos

Scope: the diff of AZ-4931 to AZ-4934. Date: 2026-12-27. **Verdict: PASS**, no open finding above Low.
The zip code had an independent reviewer (read only), who found no lost data and no way out of the folder. All nine findings are
fixed; the ones about security are listed as fixed below.

| Check | Result |
|-------|--------|
| Dependencies | `@zip.js/zip.js` 2.29.0, pinned, BSD-3-Clause, no dependencies of its own; `bun audit`: no advisory |
| Untrusted archives | Parsed in the Worker of the browser, never on the server. Names are made safe, sizes counted while unpacking, checksums checked, overlapping entries refused, at most 100,000 entries and a list of 64 MiB |
| Encryption | Written: only WinZip AES-256 (AE-2), key from the password by PBKDF2 with 1,000 rounds of SHA-1, which the format fixes; hence at least 12 characters. The old ZipCrypto is read, never written |
| Passwords | Only in the memory of the page and the Worker; in no log, request or storage |
| Access | Reads and uploads go through the share the person has; viewers get no action that writes. A drop that would give other people access asks first |
| Content security policy | Unchanged; the zip and drag flows run under it in Chromium without a violation (zip) |
| More decoders | `pcm_bluray`, `ac3`, `pgssub` only, in the container without network, secrets or write access. `video/mp2t` is never served inline |
| Migration | Goes by the file name; the decoder checks the bytes itself, so a wrong name costs one failed job |

| # | Severity | Finding | Remediation |
|---|----------|---------|-------------|
| 1 | High | A small zip with very many equal names hung the Worker, and all transfers with it | Fixed: counting goes on from the last number; test with 20,000 names |
| 2 | Medium | Unpacked content of a protected zip stayed in the browser for a day when one file of it failed or was only downloaded | Fixed: removed as soon as no row can read it; test |
| 3 | Medium | Marks that turn the reading direction could hide the real ending of a file name | Fixed: replaced with `_`; test |
| 4 | Low | One wrong password in 256 passed when a zip with the old encryption had an empty file | Fixed: a file with content is checked first |
| 5 | Low | A closed tab leaves unpacked files in the private storage of the browser until the first visit after a day | Accepted: whoever reads that disk can read the browser's session too |
| 6 | Low | The names of the files in a protected zip are readable | Of the format; the dialog says so |
