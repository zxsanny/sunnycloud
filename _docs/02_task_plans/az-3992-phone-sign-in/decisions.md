# Design decisions: phone sign-in (AZ-3992)

## Asked

### D31: the browser half of the phone sign-in

**Needs attention because**: it is authentication, and the address the app opens becomes fixed once an app is published.
**Came up in**: implement, AZ-3992 (AC-1)
**Decision**: The server can start and finish a phone sign-in, but no page of it does. The start must be a POST from the
phone's browser (the provider's answer is accepted only in the browser that holds the binding cookie), and no page sends it
with the app's challenge. The callback ends at a relative path of the server; nothing opens `sunnycloud://auth` from there.
No document names the address the app opens, who returns to the app, or what the app hears of a failed sign-in.

**Evidence**:
- Settled: the app opens the server's sign-in page, which shows the providers (`ui_mockups/android-backup.html:70,73`); the
  return is `sunnycloud://auth?code&state` (`components/17_android_app/description.md:54`); the callback answers a relative
  `return_to` with `code` added (`api_v1_surface.md:133,294`); a GET that changes state is refused
  (`11_http_api/src/registry/validate.rs:11,81`), so a page has to send the POST.
- Web app: every sign-in is `client_kind: 'web'` (`src/web/src/lib/auth/login.ts:20`); a signed-in browser is sent on to the
  files page (`src/web/src/pages/SignInPage.svelte:35`); routes `src/web/src/app/routes.ts`.
- Checks: AZ-3992 AC-1 and AC-6, AZ-3672 AC-1, AZ-3978 AC-1 and AC-3, IT-17-7, ST-17-2, AC-54, AC-56, AC-76.
**Not verified**: whether every phone browser opens the app without a tap; the two pages in a real Custom Tab.

| | A: two small web pages | B: one sign-in page, and the API returns to the app |
|---|---|---|
| What happens | The app opens `/app-sign-in?client&code_challenge&state`. The user picks a provider there. `/app-return` opens the app by itself and also shows a button "Return to the app". A failure is shown on the first page, with "Try again" and "Back to the app" | The start page is the same. The callback ends at a new API route that answers with a redirect to `sunnycloud://auth` |
| Reversible | costly after the first published app (address and parameter names); the pages themselves change freely | the same |
| If it is wrong | nothing without the verifier; another app on the phone could run a whole sign-in itself, which the required tap limits | the same; a browser that refuses the jump leaves the user on an empty page |
| Standard | system browser, PKCE, private scheme (RFC 8252), return page with a button | the same; Immich has such a route |
| Critical resource | none named | none named |
| Automation | by itself; one tap when a browser blocks the jump | by itself; no way out when a browser blocks it |

**Simplest alternative**: parameters on `/login` instead of a page of its own. An older server would ignore them and sign the
user in to the web only, and the page would have to behave differently for a signed-in browser.

**What goes wrong → what happens**

| who or what is wrong | A | B |
|---|---|---|
| The sign-in takes longer than 10 minutes, or the code waits longer than 2 | an error and "Try again" | the same on the start page; after the callback only the app's error |
| A failure at the provider | shown, and the app can be told | the web sign-in page; the app hears nothing |
| A link with a stranger's challenge | the app drops the code: foreign state | the same |
| Another app claims `sunnycloud://` | it gets a code it cannot exchange | the same |
| Android ends the app while the browser is open | the app shows its sign-in again | the same |

**Recommendation**: A, decided by automation: the only one where a blocked jump or a failure has a way back to the app.
**Second opinion**: the same two pages with a required tap: agrees.
**Outcome**: A (owner, 2026-12-11)
**Flagged**: AZ-4612, `revisit-security`

### D32: the name of the app's private address

**Needs attention because**: it is part of the sign-in and cannot change for installed apps.
**Came up in**: the second opinion on D31
**Decision**: The documents fix `sunnycloud://auth`. RFC 8252 section 7.1 asks for a reversed domain name the author
controls, so that two apps do not pick the same one. Today nothing is published, so a change costs a few lines.

**Evidence**: `components/17_android_app/description.md:54`, `epics/E-27_android_app.md:26,98`, AZ-3992, AZ-3672, AZ-3978.
**Not verified**: whether the owner holds the domain `sunnycloud.org`, which the app id `org.sunnycloud.backup` names.

| | A: `org.sunnycloud.backup://auth` | B: `sunnycloud://auth` |
|---|---|---|
| Reversible | yes before the first published app, no after it | the same |
| If it is wrong | nothing: PKCE makes a code useless to another app | nothing; a clash shows the user a list of apps, or the sign-in fails |
| Standard | RFC 8252 section 7.1 | common, against that section |
| Critical resource | none named | none named |
| Automation | by itself | by itself |

**Recommendation**: A, the standard form, at no cost now.
**Second opinion**: raised by it; it names the same form.
**Outcome**: `com.zxsanny.drive://auth` (owner, 2026-12-11). The owner holds zxsanny.com and not, as far as known, sunnycloud.org, so this is the reversed domain RFC 8252 asks for. The app id `org.sunnycloud.backup` stays; whether it changes is to be settled before the first release.
**Flagged**: AZ-4612, `revisit-security`
