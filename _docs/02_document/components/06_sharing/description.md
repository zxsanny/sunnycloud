# 06_sharing — Share links and shares between users

> Shares between users (ADR-020, epic E-34): `PgUserShareService` (`members.rs`, statements in `member_repo`) over `node_shares`, and `PgShareGuard`, which 02 calls inside a member's write. Rules: `../../contracts/06_sharing/user_shares.md`. The rest of this file describes the links.

## 1. High-Level Overview

**Purpose**: Create, list, revoke and resolve revocable share links to a file, for visitors without an account (v1.0 sharing is by link only).

**Single responsibility**: link lifecycle and visitor access decisions (token lookup, uniform not-found, password check, access grant, abuse limits, audit). It resolves *what* a link points at through `TreeReader::resolve_live_file` (implemented by 02_tree) and never serves bytes: byte streaming, Range and the content-serving headers belong to 03_transfer / 11_http_api, which compose the two.

**Architectural pattern**: service over one repository; stateless constant-work lookup; short-lived signed access grant instead of a grant table.

**Scope in**: `share_links`, token generation/hash, expiry, optional Argon2id password, revoke, uniform 404 behavior, per-link and per-IP failure counters, audit events, the account-erase hook for `share_links`.
**Scope out**: content streaming, allowlisted inline types, `nosniff`/CSP (11 + 03); node moves/renames (links follow the node id automatically); vault fragment keys (v1.2: the client appends the key to the URL fragment; the server stores nothing extra and has no special case).

**Upstream dependencies**: `contracts` ports only (see Ports); helpers (ids_hashing, clock, audit, config, error, ratelimit, db). The owner principal is checked at the boundary by 11 through 01's `Authenticator`; 06 receives a plain `AccountId`.
**Downstream consumers**: through ports only; see Ports.
**No cycle**: 02 does not know sharing; purged targets remove links by `ON DELETE CASCADE`.

## 2. Internal Interfaces

### ShareService (owner side)
| Method | Input | Output | Errors |
|---|---|---|---|
| `create` | account, node id, `expires_in?` (default `share_default_ttl`), `password?`, `upload_limit?` (bytes; makes it an upload link) | `CreatedShare{id, token (plaintext, only here), url_path, expires_at, has_password}` | `TargetNotFound` (`Gone`: other accounts' ids, tombstoned, purged), `TargetNotShareable` (a folder for a download link; a file or the root folder for an upload link; anything in a vault), `ExpiryOutOfRange`, `UploadLimitOutOfRange` |
| `list` | account, optional node id | `[ShareInfo]` (no token) | none |
| `revoke` | account, share id | `()` idempotent | `NotFound` |
The revoke of an upload link takes the owner's account lock and ends 03's unfinished uploads of the link in the same transaction (`UploadLinkSessions`); receiving is in `upload_link.rs` (`authorize_upload`, `PgUploadLinkGuard`), contract `../../contracts/06_sharing/upload_links.md`.

Scope for all: `SessionOnly` (device tokens get 403, AC-57). A download link targets a file (decision 15), an upload link a folder (AZ-4787, ADR-027); `create` refuses the other kind with `TargetNotShareable` (a folder is told apart from a gone node by `kind`, not by the error of a lookup). Vault files cannot be link-shared in v1.2 either (`TargetNotShareable`): `create` reads `LiveFile.vault` from 02's `resolve_live_file` (the node's `vault_id`, E-30/c01, AZ-3927); 06 never calls 20. The vault root is refused as well. `PgShareGuard::is_shared` counts a live upload link, so its folder cannot become a vault; it has no clock and uses SQL `now()`, the one exception to the rule on `Clock` below. A folder that became a vault in the same moment opens nothing: every visit reads the membership again.

### PublicShareService (visitor side, no account)
| Method | Input | Output | Errors / outcomes |
|---|---|---|---|
| `open` | token, `Option<AccessGrant>`, client IP | `ShareOpen::Available{name, size, media_type, content_hash, expires_at}` \| `Upload{name, expires_at, bytes_left}` \| `PasswordRequired` \| `NotFound` | `RateLimited{retry_after}` |
| `verify_password` | token, password, IP | `AccessGrant{value, expires_at}` | `NotFound`, `WrongPassword`, `RateLimited` |
| `authorize_content` | token, `Option<AccessGrant>`, IP, `starts_download: bool` | `ShareContent{account_id, node_id, revision_id}` | `NotFound`, `PasswordRequired`, `RateLimited` |
| `authorize_derived` | token, `Option<AccessGrant>`, IP | `ShareDerived{account_id, file: LiveFile}` | `NotFound`, `PasswordRequired`, `RateLimited` |
`NotFound` is one variant for unknown, expired, revoked, tombstoned or purged: identical status, body and headers, and the lookup does the same work in each case (one indexed read by hash, then decisions in code, constant-time branch padding) so the median timing differs by under 1 ms (AC-12). Expiry boundary (G-06-3, decided 2026-11-07): a link is live while `expires_at > now`; `expires_at <= now` is `NotFound`, uniform with missing and revoked; `now` comes from the injectable `Clock`, never from SQL `now()`. `PasswordRequired` is returned only for a live password link without a valid grant of its own (`open` takes the grant on the same terms as `authorize_content`, below; with a valid grant it answers `Available`, so the public page can show the file after the password). `authorize_content` re-checks the link and the target on every content request with no cache at all (owner decision 2026-11-14, within the `share_lookup_cache` bound), so revocation, expiry or file deletion answers `NotFound` on the next call (AC-12, AC-77: within 5 s); it runs the same lookup as `open`, then one `resolve_live_file` read (the dummy target for a dead link, so its not-found cases run the same statements); it returns the *current* revision so a save-in-place edit is visible and the link survives (AC-34). The caller (11/03) streams `revision_id` for `account_id`. `starts_download` is set by 11 when the request has no `Range` header or its range starts at byte 0; only then, and only for an allowed call, is `share_accessed` audited (subject the link, detail `account_id`, `node_id`, `revision_id`, no actor), so one download start writes one event however many Range requests follow. A password link on a live file is allowed with a valid grant of its own (AZ-3699); an expired, altered, empty, oversized or other link's grant counts as absent, and a link without password ignores grants. An upload link or a gone node answers `NotFound` here.
`authorize_derived` (AZ-4310, contracts part 3 1.1.0) is the share thumbnail and preview check of 11 and 08: it runs the one path of `authorize_content` (`content.rs` `allowed_file`: same lookup, liveness, grant and invalid-token rules, same statements in every not-found case) and returns the link's account with the `LiveFile` as 02's `resolve_live_file` read it (the argument of `DerivedOpener::open_derived_for`); it never audits `share_accessed`, because a thumbnail is not a download start. `PgShareService` implements `PublicShareService` (`public.rs`); the four operations are reachable only through that port (their bodies are crate-private methods in `public.rs`, `password.rs` and `content.rs`), so the composition root hands the same service to 11.

### AccountLifecycleHook (implemented here)
`PgShareLifecycle` (`lifecycle.rs`, statements in `share_repo`). `initialize(tx, account)` does nothing. `erase_batch(account, limit) -> EraseProgress{remaining}` deletes up to `limit` of the account's `share_links` rows (revoked ones included, tens at most, normally one batch) in one short account-scoped transaction and returns how many are left; an account with none left reports 0 again. Links stop resolving once their rows are gone, at most one `account_delete_interval` after the deletion request; a tombstone behaves as missing meanwhile. Revoking per node is not needed.

## Ports (crate `contracts`)
| Direction | Port | Counterpart | Used for |
|---|---|---|---|
| Provides | `ShareService`, `PublicShareService` | 11 | owner routes, public routes (11 then streams `revision_id` through 03's `DownloadService`) |
| Provides | `AccountLifecycleHook` impl | 01 (initialize), 07 (erase_batch) | delete the account's links at account deletion |
| Requires | `TreeReader` (`resolve_live_file`, `get_node`) | 02 | live file lookup on create and on every content request (`kind` separates folder from gone; `get_node` supplies the name) |
| Helpers | `AbuseLimiter` (08_ratelimit), `AuditWriter` (04_audit), `Clock`, `Db` | | |

## 3. External API Specification (routed by 11_http_api)
| Endpoint | Method | Auth | Rate limit | Description |
|---|---|---|---|---|
| `/api/v1/shares` | POST, GET | SessionOnly | normal | create (201, token shown once), list own |
| `/api/v1/shares/{id}` | DELETE | SessionOnly | normal | revoke |
| `/api/v1/public-shares/{token}` | GET | Public | 100 invalid tokens/min/IP | metadata or uniform 404 / `password_required` |
| `/api/v1/public-shares/{token}/password-verifications` | POST | Public | 10 wrong/link/10 min | body `{password}` -> grant (sent as an HttpOnly, path-scoped cookie by 11) |
| `/api/v1/public-shares/{token}/content` | GET | Public (+grant) | shared with above | bytes via 03; Range allowed; `share_accessed` audited once per download start (no `Range` header or a range starting at 0) |
Token in the path is required by shareable URLs, so 11 must redact `/public-shares/*` segments from access logs and Caddy logs (NFT-SEC-16). `password_required` response shape: HTTP 401 with `{code: "password_required"}` (closes test-spec gap G-9).

## 4. Data Access Patterns
**Owned table**: `share_links` (`id`, `account_id`, `node_id` composite FK `ON DELETE CASCADE`, `token_hash` UNIQUE, `password_hash`, `expires_at` NOT NULL, `revoked_at`, `created_at`).
| Query | Frequency | Hot | Index |
|---|---|---|---|
| Lookup by `token_hash` | High on visits (every content request) | Yes | UNIQUE `token_hash` |
| Resolve target through `TreeReader` (`resolve_live_file` + `get_node`, 2 PK reads) | per visit | Yes | PKs |
| List by account / node | Low | No | `(account_id)`, `(node_id)` |
Cache: none (owner decision 2026-11-14); every visit re-reads the row and the target. Cross-account token resolution runs in the system RLS scope before the owner is known; this is the single place outside admin/janitors allowed to do so and it is confined to the lookup function. Storage: tens of thousands of rows at most. **Rollback**: none; revoke is a column.

## 5. Implementation Details
**Token**: 256-bit random with prefix `sc_shr_`, SHA-256 stored (helper 05). **Password**: Argon2id PHC string; verification limited by a semaphore (`share_password_max_concurrency`, default 4, owner decision 2026-11-14) so password attempts cannot exhaust CPU (hash-cost DoS, NFT-SEC-06); not performed for tokens that do not exist. `verify_password` runs the lookup of `open` first; a token that is not a live password link (a live link without password included, owner decision 2026-11-14) answers `NotFound` with no permit and no hash. Otherwise the PHC string is read in the owner's scope, a permit is taken and Argon2id verifies on tokio's blocking pool with the parameters stored in that PHC string (share create's, so a later change of `share_argon2_params` locks no link); the blocking task owns the permit, so a visitor who disconnects does not free it early.
**Access grant**: stateless value `HMAC(share_grant_key, token_hash ‖ expires_at)` with `share_grant_ttl` (24 hours for an upload link, so a long upload does not stop), never later than the link's expiry; bound to that link only, revoked implicitly because `authorize_content` re-reads the link. Encoding (AZ-3699): HMAC-SHA-256 over the 32-byte token hash followed by `expires_at` as big-endian unix microseconds; `AccessGrant.value` is the 32-byte tag as URL-safe base64 without padding (43 characters, cookie-safe), `AccessGrant.expires_at` travels beside it (11's cookie `<expires_at µs>.<value>`). The check refuses an expiry `<= now` and any value that is not 43 bytes, then recomputes the tag for the link presented and compares in constant time (`sc_ids::ct_eq`, `subtle`). `PgShareService::new` refuses a missing or short `share_grant_key` itself, so no service signs with a weak key. `share_grant_key` is a Docker secret (decision 15); the server refuses to start without it.
**Grant key check (decided 2026-11-07)**: `ShareConfig` validation in this crate is the single entry point. It refuses a `share_grant_key` that is missing, unreadable, empty or shorter than 32 bytes, with a problem that names `share_grant_key`. The composition root of `serve` (12) calls it before it binds the listener. E-01's secret loader only checks that the secret file exists and is readable; it does not repeat the length rule. Covered by IT-06-12.
**Abuse counters** (in memory, helper 08 `AbuseLimiter`, one per server, built by 12 and passed to `PgShareService::new`; AZ-3701, `abuse.rs`): 10 wrong passwords per link per 10 min (`SharePasswordLink`); 100 invalid tokens per minute per IP (`ShareTokenIp`, the IP in canonical form). Invalid tokens: the IP is checked before the lookup of `open`, `authorize_content`, `authorize_derived` and `verify_password` (one counter for the four; `verify_password` counting unknown tokens is the stricter reading of the AZ-3701 flag, proposed, awaiting the E-16 owner), and every `NotFound` answer of the four counts, so the not-found cases do the same limiter work; a limited IP gets `RateLimited` on every token, a live one included, so the limit cannot confirm a guess; valid tokens never count. Wrong passwords: a password attempt on a live password link takes one token of the link's bucket before the PHC read and Argon2 (`record_failure` as an atomic reservation, so 50 parallel attempts from 50 IPs run at most 10 checks, ST-06-6); an empty bucket answers `RateLimited`; a wrong password keeps the token taken; the right password clears the link's counter (the limiter has no one-token refund), so the wrong guesses before a success are forgotten. Each exhaustion (`Tripped`) writes one `abuse_trip` event (best effort: subject the link for the password limit, `ip` the caller, detail `limit`) and one WARN line `share abuse limit tripped` with `limit` and the link id or `ip_hash` (first 8 bytes of SHA-256 of the IP text, a pseudonym, not anonymity); never the token or password. `auth_rate_limited_total{limit=share_password|share_token_ip}` comes from the limiter's stats. `PgShareService::password_checks_run()` counts the Argon2 checks started.
**Correct password while the link is limited (G-06-2, decided 2026-11-07)**: `verify_password` checks the per-link counter before any Argon2 work; while the counter is limited the answer is `RateLimited{retry_after}` even for the correct password (same as device approvals, NFT-SEC-05 step 2). Reason: accepting it would let an attacker keep guessing at no cost, since the limiter would confirm a guess, and refusing keeps Argon2 verifications per link at most 10 per window (ST-06-6, NFT-SEC-06). Trade-off: ten wrong guesses lock the link for the window (`share_wrong_password_limit` / `_window`), legitimate viewers included.
**Libraries**: `argon2`, `hmac`/`sha2`, `subtle` (constant-time compare). **Errors**: typed variants above; no catch-and-continue. `share_created` and `share_revoked` are written with `AuditWriter::record_in` in the link's transaction and fail closed (a failed audit write rolls the change back and answers `Unexpected`); only `share_accessed` is best-effort (logged at ERROR, counted, never in the response). **Token**: `url_path` = `/s/<token>` (16's public page); `CreatedShare`'s `Debug` hides both the token and `url_path`; revoked links are not listed (expired ones are, with their `expires_at`).

## 6. Configuration keys
`share_default_ttl` (7 d), `share_max_ttl` (365 d; a longer `expires_in` gives `ExpiryOutOfRange`, decision 15), `share_lookup_cache` (1 s; an upper bound, met with no cache), `share_grant_ttl` (10 min), `share_wrong_password_limit` (10) and `_window` (10 min), `share_invalid_token_limit` (100/min/IP), `share_password_max_concurrency` (unset = 4 in `ShareConfig`; 0 or more than tokio's semaphore holds fails start validation naming the key), `share_argon2_params` (`m,t,p` = memory KiB, passes, lanes; unset = argon2 `Params::DEFAULT` 19456,2,1; a value that is not three integers or that argon2 refuses fails start validation naming the key), `share_grant_key` (secret; at least 32 bytes, checked by `ShareConfig` validation, see §5). Tests use short TTLs and windows.

## 7. Security notes
Only hashes at rest, tokens never logged. Missing/expired/revoked indistinguishable from outside. The visitor path never reveals the owner, account id or path, only name, size and type of the target. Content decisions (inline allowlist image/jpeg, png, gif, webp, avif, video/mp4, webm; else attachment, `nosniff`, sandbox CSP) are applied identically to share content by 11 (AC-47). Audit events `share_created`, `share_revoked`, `share_accessed` with IDs only. Device tokens cannot create (403).

## 8. Dependency graph
Implement after: helpers, `contracts`. Depends on no component crate; integration tests run against the real 02 behind `TreeReader` (no fake store). Blocks: 11 public routes, 16_web_app. No dependency on 03 (11 composes them).

## 9. ACs, tests, acceptance
**ACs [release]**: AC-12 [v1.0]; AC-20 (share password and invalid-token limits) [v1.0]; AC-34 (link survives save-in-place) [v1.0]; AC-47 (served-type rules, shared with 11) [v1.0]; AC-57 (create-share is session-only) [v1.0].
**Interaction AC folded in**: AC-77 (link follows rename/move; delete answers missing within 5 s) [v1.0]. Test ID added in Step 5 (pending).
**Tests**: FT-P-36, FT-P-37, FT-P-38, FT-P-39, FT-P-57; FT-N-09, FT-N-10, FT-N-11, FT-N-24; NFT-SEC-06, 16, 17, 18, 19; NFT-RES-25 (clock skew on expiry).
**Acceptance (observable)**: link opens in at most 2 s and returns the original bytes; unknown, expired and revoked tokens return byte-identical responses with median timing within 1 ms; 11th wrong password in 10 min gets 429 with `Retry-After`; revoke or file delete makes the link 404 within 5 s; rename/move and save-in-place keep it working; token cannot be recovered from the database or logs.

## 10. Logging
ERROR DB failure; WARN abuse trip (link id or IP hash, never token); INFO create/revoke (IDs). Structured JSON.

## 11. Risks
Folder links are out of scope for v1.0 (decision 15). Path-borne tokens depend on log redaction in 11. Constant-work lookup depends on a measured test (median within 1 ms) on the REF-SRV. Account deletion removes links through the erase hook driven by 07; 07 runs this hook first, so a deleting account's links stop within one `account_delete_interval` (5 s).

## Erase from the trash (AZ-4699)

`PgShareLifecycle` also implements `ErasedNodesHook` (ADR-008): when the owner deletes trash items for good, 02 calls it in its own transaction and the member shares (`node_shares`) and links (`share_links`) on those nodes are deleted.
