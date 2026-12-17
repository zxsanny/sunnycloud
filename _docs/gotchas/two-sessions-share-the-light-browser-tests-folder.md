---
title: Two checkouts that run the light browser tests at the same time break each other; the recording folder and the ports are fixed
applies_when: `bun run test:ui` (or the web job) fails with ENOENT on `/tmp/sunnycloud-web-ui-results/.playwright-artifacts-0/...`, or with port 4173 or 4174 in use
source: 2026-12-17, AZ-3675: the web job of the vault worktree failed while the main checkout ran the same tests
---

Playwright empties its output folder at the start, and `src/web/playwright.ui.config.ts` puts it in one place for every checkout.
The ports 4173 and 4174 are fixed too. Look for another run first (`pgrep -af 'playwright test --config playwright.ui'`), wait for its
end, and give the own run its own folder: `UI_OUTPUT=<folder> bun run test:ui`.
