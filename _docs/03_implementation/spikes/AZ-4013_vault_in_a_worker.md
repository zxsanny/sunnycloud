# Record AZ-4013: a 100 MiB file through the vault core in a module Worker [v1.2]

**Ticket**: AZ-4013 (E-29), component 19_vault_core
**Run**: 2026-12-16, batch 235
**Host**: developer workstation (Linux x86_64), Playwright's Chromium 158 and WebKit 27.2. Not the reference hardware: the times below are no evidence for AC-14.

## Result in short

The release module runs in a module Worker of a Vite production build under the content security policy of `deploy/compose/Caddyfile`, with 0 violations. A 100 MiB file comes back byte for byte in both browsers. The module's own memory does not grow with the file.

## Measurements

| What | Chromium 158 | WebKit 27.2 |
|---|---|---|
| Violations of the policy | 0 | 0 |
| 100 MiB encrypted, then decrypted | equal | equal |
| Time to encrypt / decrypt | 0.85 s / 1.81 s (with the comparison) | 0.79 s / 1.80 s (with the comparison) |
| 20 unlocks at the default costs, p95 / median | 163 / 158 ms | 198 / 162 ms |
| Memory of the module: at start / unlocked / highest | 2.4 / 69.6 / 69.6 MiB | 2.4 / 69.6 / 69.6 MiB |
| Memory of the page's process: before / highest / at the end | 92 / 253 / 203 MiB | 258 / 689 / 448 MiB |
| Calls after `lock` on the vault and on an open file | `Closed` | `Closed` |
| A file of 100 MiB + 1 byte | `TooLarge`, limit 104857600 | the same |

- The 69.6 MiB are Argon2's 64 MiB. WebAssembly memory never shrinks, so they stay until the Worker ends.
- The process also holds the test's own file and the encrypted copy; WebKit keeps more of both in memory. NFT-RES-LIM-08 (at most 250 MB over the baseline) is measured at the system tier on the real page, not here.
- Safari on the owner's Mac: `NOT-RUN(H-MAC)`.

## Size of the module

| Build | Bytes | With gzip |
|---|---|---|
| As shipped | 3,064,013 | 1,080,769 |
| The same without zxcvbn (the strength check of a new passphrase) | 418,623 | 155,870 |

The strength check is 86 % of the module. One module is kept: only the vault page loads it, and the browser caches it. A second module without the check, for opening only, would save about 0.9 MB on the first visit of a browser that never creates a vault or changes a passphrase.

## What the page must do

1. **End the Worker when the vault is locked.** `lock` wipes every key inside the module. It does not reach the passphrase as the browser passed it, nor what zxcvbn copied while a new passphrase was checked; only the end of the Worker frees that memory.
2. Fill a fresh array with `crypto.getRandomValues` for every call that asks for random bytes (`src/web/src/lib/vault/random.ts`). The module refuses an array of zeros, which is what a used one is.
3. Free `FileStream`, `FileId` and `EntryName` objects after use. A lock also closes those that are still held.

## How it was run

A page outside the repository started a Worker with the module, built by the web app's Vite version and served over HTTP with the policy above. The Worker encrypted the file one chunk at a time, decrypted the result and compared it with the original. Process memory is `VmHWM` and `VmRSS` of the browser's page process; the module's memory is the length of its linear memory.
