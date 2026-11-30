# Static Analysis (SAST)

**Date**: 2026-11-30
**Scope**:
- Server: `src/components`, `server`, `worker`, `decoder`, `shared`, `contracts`, `media-shared`, `migrations`.
- Clients: `src/web`, `mobile`, `desktop`, `sync-core*`, `vault-core`, `mobile_backup`.
- Tests are excluded.

## Checked and clean

- **Injection**:
  - Every SQL statement is a static constant with bind parameters. The only dynamic text is a savepoint counter (`tx.rs:88`).
  - No `Command` takes a user string. The decoder reads its input through `/proc/self/fd/9`, with protocol and format whitelists.
  - The web app has no `{@html}`, `innerHTML` or `eval`, and ESLint bans `{@html}`.
- **Access control**:
  - The account always comes from the authenticated principal, and RLS is set in the first statement of every transaction. Device tokens cannot reach session-only or admin routes (`scope.rs`).
  - Revocation takes effect within the 5 s cache TTL.
- **Tokens**:
  - Tokens are 256-bit, from `getrandom`, and stored as SHA-256 hashes.
  - OIDC uses state, nonce and PKCE S256, and the state is bound to a browser cookie.
  - Refresh reuse is detected and revokes the session.
  - Share grants use HMAC-SHA256 and are compared in constant time.
- **Cookies and CSRF**:
  - Cookies use `__Host-`, `Secure`, `HttpOnly` and `SameSite=Lax`. The refresh cookie is `Strict` with a narrow path.
  - Cookie mutations check `Origin` / `Sec-Fetch-Site`, and the WebSocket upgrade checks `Origin`.
- **Paths**:
  - Blob paths are made from UUIDs.
  - The client's `RelPath::parse` rejects `..`, absolute paths and Windows device names. Files open with `openat2(RESOLVE_BENEATH|RESOLVE_NO_SYMLINKS)`.
- **Crypto**:
  - Blobs use XChaCha20-Poly1305 STREAM with AAD = blob id and a key per blob, wrapped under the master key.
  - The updater verifies Ed25519 `verify_strict` against two compiled-in keys, rejects a serial or version that does not increase, and checks SHA-256 of the payload.
- **Data exposure**: tokens are not logged (route labels are templated), and `Secret` prints `***`.

## Findings: server

| # | Sev | OWASP 2025 | Location | Title |
|---|---|---|---|---|
| S1 | Medium | A07 / A06 | `src/shared/ratelimit/src/table.rs:57-58`, `bucket.rs:164-176` | Per-IP limits use the exact IPv6 address; a full shard evicts tripped buckets |
| S2 | Medium | A04 | `src/shared/db/Cargo.toml:14-15` (`tls-none`), `src/worker/Cargo.toml:29` | Internal hops (API to Postgres, worker to API) are plaintext: "TLS on all connections" not met |
| S3 | Medium | A07 / A01 | `src/components/08_media_jobs/src/config.rs:80-81`, `src/shared/config/src/table.rs:65-67` | Worker secret has no strength floor and no lockout; internal and ops listeners default to `0.0.0.0` |
| S4 | Medium | A09 | `src/migrations/20261105100000_create_audit_log_table.up.sql:34-49` | Runtime role can delete the whole audit log through `audit_log_purge(cutoff)` |
| S5 | Low | A04 / A07 | `src/components/01_identity/src/provider/openid.rs:51` | ID-token algorithm allowlist taken from the issuer's discovery document |
| S6 | Low | A06 | `openid.rs:29-37`, `sign_in/limits.rs:34-40` | Discovery and JWKS fetched on every sign-in begin; successful begins are not limited |
| S7 | Low | A02 | `src/components/01_identity/src/config.rs:158` | `allow_plain_http_dev` honoured in production |
| S8 | Low | A07 | `src/components/06_sharing/src/config.rs:83-95`, `registry/sharing/wire.rs:37-38` | No floor on share-password Argon2 parameters; no minimum password length |
| S9 | Low | A09 | `src/server/src/serve/setup.rs:28-37` | One-time setup token printed to stdout (`docker logs`) |
| S10 | Low | A01 | `src/components/01_identity/src/outbound/destination.rs:8-13` | SSRF guard on IdP URLs allows loopback and RFC 1918 (URLs are operator-set) |

**S1.**
- **What happens**: One IPv6 /64 gives an attacker an unlimited supply of addresses. About 100k failed requests from rotating addresses evict every bucket. That includes the per-link `SharePasswordLink` bucket, so share passwords can then be brute-forced, slowed only by Argon2.
- **Fix**:
  - Key IPv6 limits by /64.
  - Never evict a bucket that has not refilled. When the table is full, fail closed for the IP dimension.
  - Keep per-link and per-account buckets in their own table.

**S2.**
- **What is exposed**: DB credentials, metadata, the worker bearer token and decrypted media all cross these hops in plaintext. On the MVP host the hops are on loopback, so the live risk is low. In a multi-host or Compose-network install it is real.
- **Fix**: use sqlx with rustls and `verify-full`, and a unix socket or TLS for the worker link. Or record a waiver in `security_approach.md`.

**S3.**
- **What the token reaches**: `/api/v1/worker-jobs/{id}/input` returns the decrypted input of any account's job.
- **Fix**:
  - In production, require at least 32 random bytes.
  - Rate-limit failed worker authentication.
  - Default `internal_addr` and `ops_addr` to 127.0.0.1.
- **Live state**: the MVP host binds 8081 and 9090 to 127.0.0.1, so it is safe today.

**S4.**
- **What happens**: `SELECT audit_log_purge(now() + interval '1 year')` deletes every row. The rule is that the audit log is insert and select only for the runtime role.
- **Fix**: clamp inside the function, `WHERE at < LEAST(cutoff, now() - interval '<retention>')`, or move retention to the migrator role.
- **Status**: fixed in the repo 2026-11-30 (`src/migrations/20261130100000_clamp_audit_log_purge.up.sql`, 90-day floor on the database clock; test `purge_with_a_future_cutoff_keeps_rows_younger_than_ninety_days`).

**S5.** If an IdP advertises HS256, the server accepts HS256 tokens keyed with `client_secret`. Fix: `set_allowed_algs([RS256, ES256])` explicitly.

## Findings: clients

| # | Sev | OWASP 2025 | Location | Title |
|---|---|---|---|---|
| C1 | Medium | A04 / A06 (design) | `_docs/02_document/components/19_vault_core/description.md:33,44-45` | Changing the passphrase rewraps the same vault key; an old header plus the old passphrase still opens the vault |
| C2 | Medium | A03 | `src/Cargo.toml:61`, `src/vault-core/Cargo.toml:29` | Vault content stream depends on unaudited `aead-stream 0.6.0` |
| C3 | Low | A08 | `src/web/src/lib/transfer/downloadPlan.ts:4-40` | Firefox and Safari files over 2 GiB, and files without a hash, are saved unverified |
| C4 | Low | A04 / A07 | `src/web/src/lib/auth/returnPath.ts:20` | `isFollowableUrl` accepts `http:` for the provider authorization URL |
| C5 | Low | A02 | `src/desktop/daemon/src/local_index/store.rs:31`, `updater/service.rs:273` | Desktop data dir, index DB and update staging folder use the default umask |
| C6 | Low | A02 | `src/mobile/android/app/src/main/AndroidManifest.xml` | No `android:allowBackup="false"` or `dataExtractionRules` |
| C7 | Low | A08 | `src/mobile/android/app/build.gradle.kts:53` | A release build without `key.properties` is silently signed with the debug key |
| C8 | Low | A01 / A07 | `src/web/src/pages/SignInPage.svelte:13-15` | Invite token stays in the address bar and history (the share page removes its token) |
| C9 | Low | A08 / A09 | `src/desktop/daemon/src/updater/verify.rs:90`, `service.rs:182-192` | No upper bound on manifest `expires`; a frozen updater only logs WARN |

**What the client code does not have yet**: `vault-core` has only constants, the passphrase policy and the RNG (Argon2, key wrapping and the stream come with E-29). The desktop `main.rs` is empty, the updater has no keys pinned, and mobile has no sign-in yet. Recheck C1, C2, C5, C6 and C9 when those land.

**Fixes**:
- **C1**: add a vault-key rotation that rewraps every file key; offer it when the reason for a passphrase change is "compromised".
- **C2**: keep the AC-62 external review gate and the libsodium `secretstream` fallback behind one trait.
- **C4**: allow `https:` only, with `http:` in dev builds only.
- **C5**: create these paths 0700/0600, as `file_store.rs` already does.
- **C6**: turn backup off before the token store lands.
- **C7**: fail the release build when the release key is missing.
- **C8**: `history.replaceState` to `/invite`.
- **C9**: cap `expires` at, for example, 90 days, and show the check failure in the IPC status.

**Document drift**:
- `security_approach.md:9` says vault share links carry the key in the fragment, but the design says vault files cannot be link-shared in v1.2.
- Whether vault file names are encrypted is stated both ways in `19 description.md:48` and `:104`.
