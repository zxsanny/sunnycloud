---
kind: queue-item
order: 551
source: operator, chat 2026-12-19 (Google Drive import), decomposed from google-drive-import.md
origin: operator
severity: medium
depends_on: [AZ-4718]
status: ready
tracker: AZ-4722
epic: AZ-4721
created: 2026-12-19
loop: 10
branch: dev
---
# AZ-4722 Google Drive import: connect, keep the token, disconnect

**Component**: 01 identity (Google client), 11 http_api, 04 blobstore master key (token encryption)
**Complexity**: 5 points

## Problem
A person cannot give sunnycloud access to their Google Drive. The import (AZ-4723) needs a read-only Google token per
person, kept safely, and a way to take the access back.

## Outcome
- `POST /api/v1/imports/google-drive/connection` starts Google's authorization: PKCE S256, a state bound to the person's
  session, scope `https://www.googleapis.com/auth/drive.readonly` plus `openid email`, `access_type=offline`,
  `prompt=consent`; it answers the Google URL.
- Google returns to `https://<public host>/api/v1/imports/google-drive/callback`; the server exchanges the code, keeps the
  refresh token encrypted with 04's master key (never logged, never sent to a client), records the Google address, and
  redirects to the web page.
- `GET /api/v1/imports/google-drive/connection`: connected or not, and the Google address.
- `DELETE /api/v1/imports/google-drive/connection`: revokes the token at Google (`https://oauth2.googleapis.com/revoke`),
  deletes it, stops the person's job (AZ-4723). Copied files stay.
- A refresh Google rejects (`invalid_grant`: revoked by the person, or a Testing-mode token after 7 days) marks the
  connection "reconnect needed".
- Config: the OAuth client from the secret files `google_drive_client_id` and `google_drive_client_secret`; without them
  the routes answer 404 `feature_off` and `doctor` says Google Drive import is off. Both files are
  compose secrets of the api service (`deploy/compose.yml`, optional on rig: `/azaion/sunnycloud/shared/secrets/`, mode
  0444 like `provider_oidc_client_secret`); setup steps: `_docs/04_deploy/google_drive_import_setup.md`.

## Acceptance checks
Unit tests of core logic only (owner, 2026-12-02):
1. The authorization URL carries the read-only scope, offline access and the PKCE challenge; a callback with another
   session's state is refused.
2. A stored token is encrypted at rest and never appears in a response or a log line.
3. Disconnect removes the token and asks Google to revoke it once; a failed revoke still removes it and logs a warning.
4. `invalid_grant` on refresh turns the connection into "reconnect needed".

## Needs
N21 (the Google OAuth client) for a real connection; the build and its tests do not wait for it.

## Constraints
Read-only scope only. The client secret never enters git. Same-host API under `/api/v1/…`.
