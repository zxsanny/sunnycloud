# Secrets: where they are kept, which were published, how to replace one

## Where they are kept

The store `deploy/vault/mvp/` holds the secrets encrypted with SOPS + age in this **public** repository (owner decision
D15, confirmed 2026-12-23, `_docs/02_task_plans/replace-published-mvp-secrets/decisions.md` S1). What opens it is one of
two age private keys: the owner's laptop or zxstation (`~/.config/sops/age/keys.txt`, mode 0600, no passphrase). Either
one alone opens every file, also every older version in the git history. Both keys also serve the Archangel project.

If either key may have leaked: replace every value below that is in use, not only the key. A new key does not protect
what is already in the history.

## Published secrets and their state (2026-12-23)

"Old MVP" is the stack on zxstation that was stopped on 2026-12-02, when the live site moved to rig.

| Secret | Used by | State |
|--------|---------|-------|
| `provider_oidc_client_secret` | live site, Google sign-in | replaced 2026-12-23, sign-in seen in the live database; Google refuses the old value since 08:31 UTC that day |
| `apple_p8` | live site, Sign in with Apple | replaced 2026-12-23 (key `D33YALGN9P`); the owner reports the old key `L4AXDF3Z29` revoked. **Not proven yet**: the live database holds no Apple identity, so no Apple sign-in has ever completed, with either key |
| `apple.env` | live site: Services ID, Team ID, Key ID | in use, not secret; the Key ID changes with the key |
| `oidc_client_id` | live site | in use, not secret |
| `master_key` | old MVP only; rig made its own | out of use, but it still opens the old MVP's data on disk (decision S2) |
| `postgres_password`, `db_api_url`, `db_migrator_url` | old MVP only; rig made its own | out of use |
| `worker_api_token`, `share_grant_key` | old MVP only; rig made its own | out of use |
| `acme_email`, `mvp.env` | old MVP: the owner's addresses and settings | not credentials; cannot be taken back |

Never published: everything `deploy/rig/rig-secrets.sh` generates on rig, and the two Google Drive import values there.

## Replace the Google secret or the Apple key

Save the new values beside the old ones, in the git-ignored `secrets-dev/`: `provider_oidc_client_secret.new`,
`apple_p8.new`. Never paste one into a chat. Then, from the repository root:

1. Google only: `scripts/dev/google-secret-probe.sh secrets-dev/oidc_client_id secrets-dev/provider_oidc_client_secret.new`
   must say `accepted`.
2. `deploy/rig/rig-deploy.sh replace-secrets --oidc-secret-file secrets-dev/provider_oidc_client_secret.new
   --apple-key-file secrets-dev/apple_p8.new --apple-key-id <Key ID>` (leave out what does not change). It prints names
   only, recreates the api (the site is away for some seconds), waits for health and probes the pages. A blank secret
   or a file that is not a private key is refused before anything changes.
3. Sign in with Google and with Apple, then check that both arrived: `identities.last_login_at` per `provider` in the live
   database is newer than the switch (an open session answers without asking the provider). **For Apple this is the only proof**: its token endpoint gives the same answer to
   a wrong key.
4. If a sign-in fails: run step 2 again with the old file. That works until step 6.
5. Rename each `.new` over the old file, put the new Key ID into `secrets-dev/apple.env`, then
   `scripts/dev/secrets-put.sh provider_oidc_client_secret apple_p8 apple.env` and commit.
6. Disable the old secret in the Google Cloud console and revoke the old key in the Apple developer account.
7. The Google probe with the old value (`git show <commit before>:deploy/vault/mvp/provider_oidc_client_secret.sops`,
   decrypted into a temporary file) must say `refused`. Update the table above.
