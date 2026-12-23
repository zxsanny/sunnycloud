# Security audit — loop 26, the open vault selects like a folder (AZ-4761)

**Date**: 2026-12-23
**Scope**: `git diff origin/dev..loop/26-vault-like-folder` (web pages only; answers trigger T3 of `lite_loop26.md`)
**Verdict**: PASS, no findings

| Area | Result |
|------|--------|
| Dependencies | None added or changed. `bun audit --audit-level=high`: none found in 302 packages |
| Injection | Decrypted names reach the page as Svelte text and `title` / `aria-label` attributes, all escaped; no `{@html}`, no address built from a name (only node ids) |
| Access control | No new request. Move, delete and download use the calls that existed; the server decides. The bar is hidden for a vault shared to view, as the row menu's actions were |
| Cryptography | No change in `lib/vault`. A download is decrypted and checked before it is saved, as before |
| What stays after the lock | The selection holds node ids, not names, and ends with the page of the open vault. The browser spec that searches the heap and the storage after the lock passes |
| Data loss | Deleting several items asks first, one request per item with the revision it is based on, exactly as the row menu deletes one |
| Edge config | Unchanged. The browser specs run under the release Content-Security-Policy; nothing was refused |
| Logging, SSRF, infrastructure | Not applicable |
