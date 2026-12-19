---
kind: queue-item
order: 505
source: whole-stack browser run of the sharing feature, 2026-12-17 (`tests/run.sh --profile web`)
origin: test-failure
severity: medium
depends_on: []
status: done
tracker: AZ-4715
done: 2026-12-19 (dev a0e916ad; browser suites 155 passed, 0 failed)
created: 2026-12-17
---
# Signing in works again when the browser blocks storage, and the browser suites run green

## Problem
1. The sign-in page stays at "Loading sign-in options" in a browser that blocks `sessionStorage`. `SignInPage.svelte` calls
   `forgetAppAttempt()` (`src/web/src/lib/auth/appSignIn.ts`) before it loads the sign-in options, and that call throws. Since
   AZ-4612 (the sign-in of the phone app). With an error in the address, `keptAppAttempt()` throws in the same way.
2. The test "FT-P-39 MP4 control" in `src/web/tests/e2e/render-hostile.spec.ts` still expects a poster picture instead of a player.
   The app plays videos since AZ-4633.
3. Nobody saw either: the suites in `src/web/tests/e2e` need the whole stack and no CI job runs them.

## Outcome
A browser without storage can sign in. The phone's attempt is then not kept, and the page for the phone says so instead of failing.
The video test checks what the app does today. `tests/run.sh --profile web` ends with 0 failures.

## Code sections
`src/web/src/lib/auth/appSignIn.ts`, `src/web/src/pages/{SignInPage,AppSignInPage,AppReturnPage}.svelte`,
`src/web/tests/e2e/{render-hostile,render-storage}.spec.ts`. The pattern to follow: `src/web/src/lib/theme/theme.svelte.ts`.

## Acceptance checks
A unit test in which touching `sessionStorage` throws: the sign-in options appear. The browser suites pass in Chromium and Firefox.

## Needs
none

## Constraints
No new test infrastructure and no new browser tests (owner, 2026-12-02): the two old ones are only brought up to date.
