# Implementation report — loop 26, AZ-4761

One batch. `VaultFileList.svelte` (new) shows the open folder with the Files page's `browseHandlers` and `Selection`;
`OpenVault.svelte` puts the shared `SelectionBar` above it. The bar got three optional properties: `mover` (the vault's
own move dialog; it also means "inside a vault", so the question for a whole vault is not asked), `movable`, `opening`.

Review (by the author): PASS. Found and fixed: Enter held down would have downloaded a file again and again.

CI-parity: PASS for what the change touches (`src/web` only): lint, typecheck, 1436 unit tests, 12 browser specs,
production build with the vault page, `bun audit`. NOT RUN: the Rust legs and coverage (no Rust file changed), the licence
notices and the client drift check (no dependency or API change); the merge gate covers them. `vault-pipeline.spec.ts` was
adapted to the double click and not run (it needs the full stack of `tests/run.sh`).

## Discovered during implementation
| Scenario | Handling | |
|----------|----------|-|
| The server sets `vault` on everything inside a vault, not on its folder alone | `mover` | clear |
| A refused move in the vault was shown nowhere | on the row | clear |
