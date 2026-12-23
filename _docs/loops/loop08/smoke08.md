# Loop 8 smoke: replaced sign-in secrets, and the provider name Google (AZ-4760)

LOCAL_URL: http://localhost:19300 (a second acceptance stack, `ACC_NAME=sunnycloud-acc8`, removed afterwards)
Script: `_docs/loops/loop08/smoke08.mjs`. Build: merge commit `5f38decf`.

## Agent walk (2026-12-23, 7/7 PASS)

- [x] Mock issuer: the Account page and the sign-in page say "OpenID Connect" (2 checks), no page error
- [x] Google's issuer: the Account page and the sign-in page say "Google" (2 checks), no page error
- [x] The Google button leads to accounts.google.com

## On the live site (rig, release 6750cf1494b1, 2026-12-23)

- [x] Both new values are in the running container; the API is healthy
- [x] A Google sign-in reached the database after the switch (08:23 UTC)
- [x] An Apple identity was linked with the new key (08:32 UTC, the owner)
- [x] Google refuses the old secret (12 of 12) and accepts the new one

Not covered: that Apple refuses the old key. Apple's answer does not tell a good key from a bad one; the owner reports it revoked.

## For the operator

Nothing.
