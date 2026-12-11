---
kind: queue-item
order: 110
source: AZ-3992 (2026-12-10), no document names who starts the sign-in in the phone's browser
origin: agent
severity: high
depends_on: [AZ-3992]
status: todo
created: 2026-12-10
scanned:
---
# Phone sign-in: the browser pages and the way back to the app

**Tracker**: AZ-4612. **Epic**: AZ-3637 (E-27). **Complexity**: 5 points. **Component**: 16 web_app, 17 android_app.

## Problem
The server can start and finish a phone sign-in and the app exchanges the code (AZ-3992), but no web page sends the start
from the phone's browser with the app's challenge, and nothing leads from the server's relative return path to the app.
The card `_docs/02_task_plans/az-3992-phone-sign-in/decisions.md` (D31, D32) has the evidence and the options.

## Outcome
The app opens the server's sign-in page, the user picks a provider, and the browser comes back to the app signed in. A
failure, or a browser that does not open the app by itself, shows a way back.

## What exists (AZ-3992)
`SignIn.begin(serverUrl, deviceLabel)` gives the state and the challenge, `AuthReturn` and `SignIn.returned` take the
return, `BackupCore.exchange_code` stores the session. `is_valid_device_label` checks the label before the browser opens.

## Scope
- The sign-in page for a phone: providers of `GET /auth/providers`, one tap to start (never by itself), no jump to the files
  page when the browser is already signed in, `setup_required` and `invitation_required` explained, retry with the same
  challenge after a failure.
- The way back to the app, with a button. The code leaves the address bar at once.
- App: open the browser (Custom Tab or the default browser), command `signIn(device_label)` of `status_channel.md` with
  `Cancelled` for a return without a code and for a user who comes back by hand; the private address of D32 in the manifest
  and in `SignIn`.
- iOS uses the same pages (AZ-3978).
- Documents: `17_android_app/description.md`, `18_ios_app/description.md`, `16_web_app/description.md`,
  `system-flows.md` (sign-in, step 7), `api_v1_surface.md` open point 39, `status_channel.md`.

## Acceptance checks
- AC-1 (IT-17-7, ST-17-2): on the virtual phone, a tap on "sign in" ends signed in through the phone's own browser and the
  mock identity provider; Dart and the logs hold no code.
- AC-2: a refusal at the provider shows its reason, "Try again" works, and the app reports `Cancelled` when the user goes back.
- AC-3: a browser that is already signed in to the web app still signs the phone in.
- AC-4: the server redirects only to a relative path; the app address is a constant of the page (AC-56, NFT-SEC-03).

## Decided (owner, 2026-12-11)
D31: two web pages. D32: `com.zxsanny.drive://auth`. Both halves are built (`16_web_app/description.md`, section 5; `17_android_app/description.md`, AuthReturn).

## Constraints
The address the app opens and its parameter names cannot change after the first published app.
