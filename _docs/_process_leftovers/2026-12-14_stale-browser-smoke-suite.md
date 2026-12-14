---
kind: process
created: 2026-12-14
---

# The browser smoke suite in tests/e2e is stale

**Blocked**: `(cd tests/e2e && bun run test)` against the acceptance stack: 12 passed, 6 failed, 48 not run (seen on
`loop/1-text-editor`; no CI job runs the suite).

**Why**: selectors that no longer match the app.
- Five tests use `input[type="file"]`, which matches two inputs since folder upload (AZ-3939).
- `web-account-admin.spec.ts:28` uses the exact text "Admin", which the page now shows twice.

**To do**: fix the selectors, run the whole suite against a fresh stack, fix what shows up behind them. That run also
checks the edit of AZ-4635 to `smoke.spec.ts` (a hostile `.txt` name is a button now), which has not run yet.
