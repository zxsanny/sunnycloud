# Security audit — loop 27, right-click menus of the Files page (AZ-4762)

**Date**: 2026-12-23
**Scope**: `git diff origin/dev..loop/27-files-context-menu -- src` (web only; answers triggers T2 and T3 of `lite_loop27.md`)
**Verdict**: PASS, no findings

| Area | Result |
|------|--------|
| Dependencies | None added or changed. `bun audit` reports nothing |
| Injection | Names reach the page as escaped Svelte text and attributes; no `{@html}`. The blank Office files hold constant text only: no typed name goes into their XML |
| Paths in a zip (zip slip) | Somebody with edit rights in a shared folder chooses names. `safeName` replaces `/`, `\` and control characters and names made of dots; double names get a number (`zip.test.ts`) |
| Access control | No new endpoint. Every read, share and create uses an existing call and the server decides per item; a received share is read through its share. The empty-space menu is hidden from viewers, and the server refuses them anyway |
| Sharing by mistake | The title says how many items; a vault among several turns Share off; the list is read again after each change, and refused items are named |
| Integrity | Each file in a zip is checked block by block against the hash of the listed revision; one that differs is taken out and named, and the panel then does not say "checked" for all |
| Data loss | A new document has no base revision, so the server never replaces a file with it. A cancelled download leaves no file |
| Resource use | Without a save dialog the zip is limited before the first file is read. Folder pages are read one at a time, sharing sends at most four requests at once |
| Edge config | Unchanged. The browser specs run under the release Content-Security-Policy; the new allowed prefix in `bundleScan.ts` is a namespace inside a file, never requested |
| Logging, SSRF, infrastructure | Not applicable |
