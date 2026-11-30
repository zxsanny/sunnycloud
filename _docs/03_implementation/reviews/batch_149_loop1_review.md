# Code Review Report

**Batch**: 149 (AZ-3936, AZ-3937, AZ-3938) | **Date**: 2026-11-30 | **Verdict**: FAIL, then PASS_WITH_WARNINGS after one fix round

Full mode, all seven phases, one read-only pass by an independent agent; every finding checked by the parent against
the code. No `_docs/02_document/REVIEW.md`: the skill is the policy.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| F1 | High | Bug | `src/web/src/lib/files/folder.svelte.ts:104-109` | `loadingMore` stayed set when a folder was opened while a page was loading; paging in the new folder stopped for good | Fixed: a paging token (`paging`) raised by every open and by a reload that lands; `load()` resets `loadingMore`. Proving test `paging.test.ts` "does not block paging in a folder opened while a page was loading" (fails on the old store) |
| F2 | High | Bug (test) | `src/web/tests/e2e/files-browse.spec.ts:126-128` | The IT-16-16 cursor chain ignored the realtime Hello reload, which reads the first page a second time | Fixed: the case waits for the reload's first page, then checks one walk from it (`walk = afters.slice(1)`) |
| F3 | Medium | Bug | `src/web/src/lib/files/folder.svelte.ts:88-119` | A page that landed after a reload replaced the first page was appended, leaving a gap | Fixed by the same token: such a page is dropped. Proving test "drops a later page that lands after a reload replaced the first page" (fails on the old store) |
| F4 | Medium | Bug | `src/web/src/pages/files/RowActions.svelte:175-181` | Share, Rename and Move dialogs lived inside a virtual row and closed when the row scrolled out of the rendered window | Fixed: `rowDialog.svelte.ts` holds the open dialog, `RowDialogs.svelte` draws it at page level (FilesPage); it closes on a folder change and on page exit. Test `RowDialogs.test.ts` |
| F5 | Low | Maintainability | `src/web/src/pages/files/edits.ts:196-206` | Rename and move updated the store from a page module, create and delete live in the store | Fixed: `FolderStore.renameNode` / `moveNode` (one private `patchNode`); `edits.ts` removed |
| F6 | Low | Spec-Gap (test) | `src/web/tests/e2e/sign-in.spec.ts:175-179` | The two-provider AC-1 case kept a NOT-RUN skip although the batch adds the `github-oidc` variant | Fixed: skip removed, the case expects 200; AZ-3936 Status updated |
| F7 | Low | Style | `_docs/02_document/tests/environment.md:210` | Unbalanced parenthesis in the Api variant row | Fixed |

## Checked and fine

- Server change `identities[].last_login_at`: NULL handling, the account-scoped transaction (row-level security
  unchanged), every `IdentityView` construction updated, schema `required` matches the wire, the OpenAPI snapshot
  differs by exactly that property, contract docs consistent.
- "Verified" chip: emails are stored only when the provider verified them.
- Open-redirect guard and token handling (bodies only; storage, URLs, headers, cookies, console checked).
- Virtual window maths, spacer heights by attribute (no style attributes, no `{@html}`), facade imports only.
- Selection limited to loaded rows; row-menu keys; inline delete confirmations; move picker excludes moved folders.
- Harness edits (`openRowMenu`) keep each existing browser spec's intent.
- No fixed sleeps in the new Playwright specs; no non-exempt file over 500 lines.
