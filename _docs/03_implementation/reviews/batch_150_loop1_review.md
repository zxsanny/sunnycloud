# Code Review Report

**Batch**: 150 (AZ-3939, AZ-3945) | **Date**: 2026-11-30 | **Verdict**: FAIL (2 High, 2 Medium, 7 Low), all within the auto-fix matrix; one fix round, then PASS_WITH_WARNINGS

Full mode, all seven phases, one read-only pass by an independent agent; findings checked by the parent against the
code. No `_docs/02_document/REVIEW.md`: the skill is the policy.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| F1 | High | Bug | `src/web/src/lib/transfer/queue.svelte.ts:358, :372` | `capHold` not cleared when a batch ends without `batchDone`: the small-file queue stalls | Fixed |
| F2 | High | Bug | `src/web/src/lib/transfer/folders.ts:78` | Folder reuse compares names exactly; the server's `name_key` is NFC plus case fold | Fixed |
| F3 | Medium | Performance | `queue.svelte.ts:383-393`, `selections.svelte.ts:90-100` | An account-wide refusal gives every file of a selection its own row and keeps its `File` | Fixed (decided handling: stop the selection, one failed row with the count; `service.refusals.test.ts`) |
| F4 | Medium | Spec-Gap | AZ-3939 spec :70, :90; `transfer-perf.spec.ts:19-22` | AC-5 text not amended to the owner's restated PT-16-4; the 10,000-file leg has no test | Fixed |
| F5 | Low | Performance | `selections.svelte.ts:216-221` | A stopped selection with nothing in flight keeps its `FileList` | Fixed |
| F6 | Low | Bug | `selections.svelte.ts:228` | A selection whose files all failed ends `done` with a green check | Fixed |
| F7 | Low | Maintainability | `src/web/src/pages/files/Thumb.test.ts:95` | "Asks nothing on return" cannot fail | Fixed |
| F8 | Low | Spec-Gap | `contracts/16_web_app/transfer_service.md:6, :8, :139` | Contract header still 1.0.2; the vault note reserves 1.1.0 | Fixed |
| F9 | Low | Spec-Gap | AZ-3945 spec :127 | Status line "still stale" is out of date | Fixed |
| F10 | Low | Spec-Gap | `TransfersPanel.svelte:84-87` | "N of M" vs the spec's "N of M small files" | Fixed (spec amended) |
| F11 | Low | Maintainability | `service.svelte.ts:110-116` | `suspend` duplicates `failAllActive`'s collection | Fixed |

## Checked and fine

- The 200 in-flight cap (`take` admits only while `holding.size < 200`; every end removes the job), lazy `FileList`
  reading, no double commit (one batch at a time, retries reuse the commit ID and entries), cancel in every state.
- Folder creation once, parents first; dropped empty folders before files; a folder failure fails only its selection.
- `{#key}` re-keyed inputs do not drop a pick; facade-only imports; no style attributes; files within 500 lines; no
  fixed sleeps; Firefox held-route rule respected.
- AZ-3945's amendment keeps every original AC's intent; no timer or visibility listener in `src/web/src`.
