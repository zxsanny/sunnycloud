#!/usr/bin/env bash
# Asks Google whether an OAuth client secret still works, without a sign-in. Prints `accepted` or `refused`, never a value.
# usage: scripts/dev/google-secret-probe.sh CLIENT_ID_FILE CLIENT_SECRET_FILE
# It sends a made-up code: `invalid_grant` means only the code was refused, `invalid_client` that the secret is.
# Exit: 0 accepted, 1 refused, 2 anything else. There is no such check for Apple: its token endpoint answers `invalid_grant`
# to a wrong key too (tried 2026-12-23), so a new Apple key is proven by a real sign-in.
set -euo pipefail
[[ $# -eq 2 && -s "$1" && -s "$2" ]] || { echo "usage: google-secret-probe.sh CLIENT_ID_FILE CLIENT_SECRET_FILE" >&2; exit 2; }
one_line() { tr -d '\r\n' <"$1"; }
# The values reach curl through file descriptors, never as arguments.
answer="$(curl -sS -m 15 https://oauth2.googleapis.com/token -d grant_type=authorization_code -d code=made-up \
  --data-urlencode redirect_uri=https://drive.zxsanny.com/api/v1/auth/callback/oidc \
  --data-urlencode client_id@<(one_line "$1") --data-urlencode client_secret@<(one_line "$2") </dev/null)" || { echo "google: no answer"; exit 2; }
if [[ "$answer" == *'"invalid_grant"'* ]]; then echo "google: accepted"
elif [[ "$answer" == *'"invalid_client"'* ]]; then echo "google: refused"; exit 1
else echo "google: unclear answer"; exit 2; fi
