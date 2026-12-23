# Code Review Report
**Batch**: 278 (AZ-4722, 01 part) | **Date**: 2026-12-20 | **Verdict**: PASS_WITH_WARNINGS

Scope: `src/components/01_identity/src/{drive.rs, drive_repo.rs, provider/google_drive.rs}` (new), `config.rs`,
`doctor.rs`, `account_repo.rs`, `lib.rs`, `provider/mod.rs`, `sign_in/rules.rs`, `Cargo.toml`; `src/shared/config/src/table.rs`;
`src/server/src/command_config.rs`; `src/migrations/20261220100000_create_identity_google_drive_connections.{up,down}.sql`;
tests `tests/google_drive.rs`, `tests/config_providers_partial.rs`, `tests/support/{drive.rs, provider.rs, provider/offline.rs, mod.rs}`.

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | Low | Performance | src/components/01_identity/src/provider/google_drive.rs (`discover`) | Every refresh fetches Google's discovery document and key set |
| F2 | Low | Style | src/components/01_identity/src/drive.rs (`bounded`) | The log field `kind` carries the Google call's name |

### Finding Details
**F1: Every refresh fetches Google's discovery document and key set** (Low / Performance)
- Location: `GoogleDriveClient::discover`, called by `refresh`.
- Description: one access token costs three requests (discovery, key set, token). Sign-in does the same on purpose
  ("nothing is cached"). The import job asks for a token when it starts and again only after Google answers 401
  (AZ-4723 note in the batch report), so this is about one extra pair of requests an hour per running job.
- Suggestion: none now; a cached discovery is a separate change for sign-in and the import together.

**F2: The log field `kind` carries the Google call's name** (Low / Style)
- Description: the schema describes `kind` as the name of an enumeration value of a media job; here it names the call
  (`authorize`, `exchange`, `revoke`, `refresh`), also a fixed enumeration. No other field fits, and a free string is
  refused by the schema.
- Suggestion: none.

## Phases
1. Context: AZ-4722 outcome, ACs 1-4, constraints (read-only scope, the secret never in git, routes under `/api/v1`).
2. Spec compliance: AC-1 `the_consent_url_asks_for_read_only_drive_offline_access_and_pkce`,
   `a_callback_is_accepted_only_from_the_session_and_browser_that_began_it`; AC-2
   `the_refresh_token_is_sealed_at_rest_and_never_logged_or_returned`,
   `the_stored_token_is_sealed_under_the_master_key_for_its_own_account`; AC-3
   `disconnect_deletes_the_token_and_revokes_it_once`, `a_failed_revoke_still_deletes_the_token_and_logs_a_warning`;
   AC-4 `invalid_grant_marks_the_connection_reconnect_needed`. `feature_off` without the files:
   `with_no_client_configured_every_operation_is_feature_off`; one file alone refuses the start
   (`one_google_drive_client_file_alone_refuses_the_start_and_both_turn_the_import_on`). Routes come in batch 279.
3. Quality: `drive.rs` 420 lines, `doctor.rs` 477, `provider.rs` (test support) 470; SQL only in `drive_repo.rs`;
   every error typed or logged; no `unwrap` in production code.
4. Security: the state hash binds the browser, the account and the session, with a domain word no sign-in hash
   uses; the token is sealed with an AAD of its own account; it goes to Google's revocation endpoint in the form
   body only; the logs carry the account id and the failure class, never a token (tested over a whole
   connect-refresh-disconnect run). A declined consent or an unticked Drive permission stores nothing.
5. Performance: F1. One row per person, primary-key reads only.
6. Cross-task: `DriveAccess::access_token` answers `NotConnected` after a disconnect and `ReconnectNeeded` after
   `invalid_grant`; AZ-4723's job stops on both. The rows are deleted with the account (`DELETE_OWNED`).
7. Architecture: 01 reaches 04 only through `contracts::SecretSealer` (04 stays a dev-dependency, its real keyring
   in the tests); the table and its migration carry 01's domain word; the server's key group lists the two keys
   01's config reads.
