# Code Review Report
**Batch**: AZ-3954_web_vault_page | **Date**: 2026-12-17 | **Verdict**: PASS

## Findings

None open. Found and fixed before this report:

| # | Severity | Category | File | Title |
|---|----------|----------|------|-------|
| 1 | High | Bug | `src/web/src/lib/vault/vault.svelte.ts` | When the connection broke just after the server had made the vault, the page deleted the new vault's folder as a failed attempt. It now asks the server first, and deletes only after a clear refusal |
| 2 | Medium | Bug | `src/web/src/lib/vault/vault.svelte.ts` | A lock during the creation still showed the recovery key afterwards. The page stays locked now and keeps no key |
| 3 | Medium | Bug | `src/web/src/pages/vault/OpenVault.svelte` | A file dropped while the page showed a folder outside the vault would have been added there |
| 4 | Low | Spec-Gap | `src/web/src/lib/vault/texts.ts` | The limit was shown as "104.9 MB". It is "100 MB" now, as on the approved drawing |

## Checked

- **Keys stay in the Worker**: the page gets names, sizes and reasons. The only secrets it holds are what the person types and the
  recovery key while it is on the screen.
- **Nothing is called saved before it was checked**: a file that does not decrypt to the end is removed, and the row says so.
- **One way to send files**: the vault has no upload code of its own.
- **Nothing ships early**: a test builds the app without the flag and looks for the vault's code in it.
- **Page rules (CSP)**: `'wasm-unsafe-eval'` is needed for the vault core and is in the release's rules; `unsafe-eval` and
  `unsafe-inline` are not.
