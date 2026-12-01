---
title: In a Playwright spec, a `getByText` regex anchored with `^` or `$` can miss text the page shows; use `toContainText` or exact text
applies_when: writing or changing a Playwright spec under src/web/tests/e2e that finds text with `getByText(/.../)`
source: loop 1, 2026-11-30 and 2026-12-01, batches 149 and 152 (invite banner, FT-P-79 step 3 upgrade notice)
---

`getByText` with a regex matches the element's raw text, not the trimmed text the aria snapshot and a screenshot show.
Two cases cost a full stack run each: (1) the sign-in invite banner holds a bold lead plus a sentence in one element,
so `/^No account was created\./` never matched; (2) the upgrade notice's text ends in a space left by the Svelte
template (`{notice.text}` followed by an `{#if}` block), so `/Reload the page to update the web app\.$/` never matched.

Do not anchor a `getByText` regex. Find the element by role and its title (for example
`page.getByRole('alert').filter({ has: page.getByText('Title.', { exact: true }) })`) and assert with
`toContainText('...')`, which normalises whitespace. A text that is in the screenshot but "not found" is this, not a
timing problem.
