---
title: In the web harness, Firefox's page can crash on `locator.evaluateAll`; read elements through the protocol instead
applies_when: writing or changing a Playwright spec under src/web/tests/e2e that runs in Firefox (the `web` profile)
source: loop 1, 2026-11-30, batches 149 and 150 (files-browse AC-7, thumbnails IT-16-15)
---

`locator.evaluateAll(...)` ended in `Error: locator.evaluateAll: Page crashed` in Firefox (Playwright 1.65.0, the
`browsers` container) in two different cases, with and without a `page.route` holding a request; the same lines pass
in Chromium, and the app logged no error before the crash. Four runs in a row, so not a one-off.

Read element data through Playwright's protocol instead, one element at a time: `locator.count()` with
`nth(i).getAttribute(...)`, `nth(i).boundingBox()`, or locator assertions (`toHaveAttribute`, `toHaveCount`). Both
cases pass in Firefox that way. Avoid `evaluate`/`evaluateAll` in Firefox specs unless nothing else can read the value.
